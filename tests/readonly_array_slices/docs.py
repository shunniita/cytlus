"""Extract the readonly slice examples and check their independent oracles."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil

from runtime import FLAGS, ROOT, run_logged

DOCUMENT = ROOT / "docs/LANGUAGE_SPEC.md"
HARNESS = ROOT / "tests/readonly_array_slices/docs-harness.c"
REJECTED = {
    "value": (4, 17, "reference parameter requires an explicit reference argument with matching access"),
    "write": (1, 25, "cannot assign to a field or element of parameter `xs`; parameters are immutable"),
    "negative": (1, 41, "slice index `-1` cannot be negative"),
    "save": (1, 35, "a slice parameter cannot be used as a value"),
}


def extract():
    text = DOCUMENT.read_text(encoding="utf-8")
    section = re.split(r"^### ", text.split("### 読み取り専用スライス引数\n", 1)[1], maxsplit=1, flags=re.M)[0]
    matches = list(re.finditer(r"<!-- slice-example: ([a-z]+) -->\n```cytlus\n(.*?)```", section, re.S))
    blocks = [match.groups() for match in matches]
    assert len(blocks) == len(re.findall(r"```cytlus\n", section)) == 6, "unmarked or missing slice example"
    assert len({name for name, _ in blocks}) == 6, "duplicate example id"
    assert {name for name, _ in blocks} == set(REJECTED) | {"lengths", "bounds"}
    for index, match in enumerate(matches):
        name = match.group(1)
        if name in REJECTED:
            end = matches[index + 1].start() if index + 1 < len(matches) else len(section)
            message = REJECTED[name][2]
            assert "error: " + message in section[match.end():end], f"missing diagnostic for {name}: {message}"
    return blocks


def execute_example(name, generated, profile, directory):
    for tool in ("gcc", "clang"):
        resolved = shutil.which(tool)
        assert resolved, f"{tool} is required"
        stem = f"{name}-{tool}"
        obj = directory / f"{stem}.o"
        executable = directory / f"{stem}.exe"
        flags = FLAGS + ["-Dmain=slice_docs_main", "-c"]
        if profile == "freestanding":
            flags += ["-ffreestanding", "-fno-builtin"]
        result = run_logged([resolved, *flags, generated, "-o", obj], directory, f"{stem}-object")
        assert result.returncode == 0, result.stderr.decode(errors="replace")
        result = run_logged([resolved, *FLAGS, obj, HARNESS, "-o", executable], directory, f"{stem}-link")
        assert result.returncode == 0, result.stderr.decode(errors="replace")
        result = run_logged([executable], directory, f"{stem}-run")
        expected = (0, b"", b"")
        if name == "bounds":
            expected = (43, b"CYTLUS_ABORT\n", b"") if profile == "hosted" else (42, b"CYTLUS_TRAP\n", b"")
        assert (result.returncode, result.stdout.replace(b"\r\n", b"\n"), result.stderr) == expected, (
            name, profile, tool, result.returncode, result.stdout, result.stderr
        )


def check(compiler, logs):
    blocks = extract()
    logs.mkdir(parents=True, exist_ok=False)
    inputs = [DOCUMENT, HARNESS, Path(__file__).resolve(), HARNESS.with_name("runtime.py"), compiler]
    hashes = {str(path): hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs}
    (logs / "input-hashes.json").write_text(json.dumps(hashes, indent=2) + "\n", encoding="utf-8")
    for tool in ("gcc", "clang"):
        result = run_logged([tool, "--version"], logs, f"{tool}-version")
        assert result.returncode == 0, result.stderr
    for profile in ("hosted", "freestanding"):
        directory = logs / profile
        directory.mkdir()
        for name, block in blocks:
            source = directory / f"{name}.cyt"
            source.write_text(block, encoding="utf-8")
            flags = ["--freestanding"] if profile == "freestanding" else []
            result = run_logged([compiler, *flags, source], directory, f"{name}-transpile")
            if name in REJECTED:
                line, column, message = REJECTED[name]
                diagnostic = result.stderr.decode("utf-8")
                assert result.returncode == 1 and not result.stdout, (name, result.returncode, result.stdout)
                assert diagnostic.count("error:") == 1 and diagnostic.splitlines()[0] == "error: " + message, diagnostic
                assert f" --> {source}:{line}:{column}\n" in diagnostic.replace("\r\n", "\n"), diagnostic
            else:
                assert result.returncode == 0 and not result.stderr, result.stderr
                generated = source.with_suffix(".c")
                generated.write_bytes(result.stdout)
                execute_example(name, generated, profile, directory)
    assert all(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[str(path)] for path in inputs), "input changed during check"
    summary = {"accepted_examples": 1, "rejected_examples": 4, "trap_examples": 1,
               "profiles": 2, "toolchains": 2, "transpiles": 12, "executions": 8, "failures": 0}
    (logs / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"PASS slice docs: 1 accepted, 4 rejected, 1 trap; 12 transpiles, 8 C executions; logs={logs}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=lambda value: Path(value).resolve())
    parser.add_argument("logs", type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    check(args.compiler, args.logs)
