"""Execute the anonymous-function examples extracted from the public document."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

from controls import ROOT, flags, require

DOCUMENT = ROOT / "docs/LANGUAGE_SPEC.md"
EXPECTED = {"snapshot": 29, "forward": 15}
REJECTED = {
    "return": [
        (1, 14, "function types are only allowed as ordinary named function parameter types"),
        (2, 12, "function literals are only allowed in immutable let bindings or matching call arguments"),
    ],
    "store": [(3, 18, "callable bindings are only allowed as callees or matching call arguments")],
    "external": [(1, 34, "function types cannot be used in exported function signatures at the external C boundary")],
}


def extract(document):
    section = document.read_text(encoding="utf-8").split("### 呼び出し中に使う無名関数\n", 1)[1].split(
        "### 関数引数の参照\n", 1)[0]
    matches = list(re.finditer(r"<!-- closure-example: ([a-z]+) -->\n```cytlus\n(.*?)```", section, re.S))
    names = [match.group(1) for match in matches]
    require(len(names) == len(set(names)) == section.count("```cytlus\n") == 5, "missing or unmarked example")
    require(set(names) == EXPECTED.keys() | REJECTED.keys(), names)
    for index, match in enumerate(matches):
        end = matches[index + 1].start() if index + 1 < len(matches) else len(section)
        description = section[match.end():end]
        for line, column, message in REJECTED.get(match.group(1), []):
            require("error: " + message in description, (match.group(1), "missing published diagnostic"))
            require(f"{line}行{column}列" in description, (match.group(1), "missing published location"))
    return [(match.group(1), match.group(2)) for match in matches]


def execute(name, generated, profile, output, run):
    for compiler in ("gcc", "clang"):
        label = f"{name}-{profile}-{compiler}"
        obj = output / (label + ".o")
        exe = output / (label + (".exe" if os.name == "nt" else ""))
        compiled = run([compiler, *flags("c99", "O2", profile), "-c", generated, "-o", obj], label + "-compile")
        require(compiled.returncode == 0, (label, compiled.stderr))
        linked = run([compiler, obj, output / "host.c", "-o", exe], label + "-link")
        require(linked.returncode == 0, (label, linked.stderr))
        actual = run([exe], label + "-run")
        require((actual.returncode, actual.stdout, actual.stderr) == (EXPECTED[name], b"", b""),
                (label, actual.returncode, actual.stdout, actual.stderr))


def check(cli, document, output):
    output.mkdir(parents=True, exist_ok=False)
    records = []
    results = dict(passed=False, records=records)
    inputs = [document, Path(__file__).resolve(), Path(__file__).with_name("controls.py").resolve(), cli]
    hashes = {str(path): hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs}

    def run(argv, label):
        result = subprocess.run([str(item) for item in argv], cwd=ROOT, capture_output=True, timeout=30)
        (output / (label + ".stdout")).write_bytes(result.stdout)
        (output / (label + ".stderr")).write_bytes(result.stderr)
        executable = Path(shutil.which(str(argv[0])) or argv[0]).resolve()
        records.append(dict(argv=[str(item) for item in argv], cwd=str(ROOT), exit=result.returncode,
                            executable=str(executable), executable_sha256=hashlib.sha256(executable.read_bytes()).hexdigest(),
                            stdout=result.stdout.decode(errors="replace"), stderr=result.stderr.decode(errors="replace")))
        return result

    try:
        blocks = extract(document)
        for tool, label in (("gcc", "gcc"), ("clang", "clang"), (sys.executable, "python")):
            result = run([tool, "--version"], label + "-version")
            require(result.returncode == 0, (tool, result.stderr))
        (output / "host.c").write_text("#include <stdlib.h>\nvoid cytlus_trap_handler(void) { abort(); }\n", encoding="utf-8")
        for profile in ("Hosted", "Freestanding"):
            for name, block in blocks:
                source = output / (name + ".cyt")
                source.write_text(block, encoding="utf-8")
                label = name + "-" + profile
                result = run([cli, *(["--freestanding"] if profile == "Freestanding" else []), source], label + "-generate")
                if name in EXPECTED:
                    require(result.returncode == 0 and not result.stderr and result.stdout, (label, result.stderr))
                    generated = output / (label + ".c")
                    generated.write_bytes(result.stdout)
                    execute(name, generated, profile, output, run)
                else:
                    diagnostic = result.stderr.decode("utf-8").replace("\r\n", "\n")
                    require(result.returncode == 1 and not result.stdout, (label, result.returncode, result.stdout))
                    messages = re.findall(r"^error: (.*)$", diagnostic, re.M)
                    require(messages == [entry[2] for entry in REJECTED[name]], (label, diagnostic))
                    locations = re.findall(r"^ --> (.*)$", diagnostic, re.M)
                    require(locations == [f"{source}:{line}:{column}" for line, column, _ in REJECTED[name]],
                            (label, locations))
        require(all(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[str(path)] for path in inputs),
                "input changed during check")
        results.update(passed=True, accepted_examples=2, rejected_examples=3, profiles=2, toolchains=2,
                       transpiles=10, executions=8)
    finally:
        results["input_sha256"] = hashes
        results["artifact_sha256"] = {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                                      for path in output.iterdir() if path.suffix in (".cyt", ".c", ".o")}
        (output / "results.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    print(f"PASS closure docs: 2 accepted, 3 rejected; 10 transpiles, 8 C executions; logs={output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--output", type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--document", type=lambda value: Path(value).resolve(), default=DOCUMENT)
    args = parser.parse_args()
    check(args.compiler, args.document, args.output)
