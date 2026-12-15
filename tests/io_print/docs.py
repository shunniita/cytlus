"""Check the io examples in docs/LANGUAGE_SPEC.md and docs/TRAITS.md, and examples/hello.cyt.

Each `<!-- io-example: NAME -->` block (optionally `NAME --freestanding`) is followed either by
the documented rejection (a text block with the exact diagnostics) or by its exit code and the
expected standard output and standard error. Accepted examples run in the hosted profile with
GCC and Clang; a stream the document does not show must be empty.
"""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
DOCUMENTS = [ROOT / "docs/LANGUAGE_SPEC.md", ROOT / "docs/TRAITS.md"]
HELLO = ROOT / "examples/hello.cyt"
HELLO_EXAMPLE = "io-hello"
WARNINGS = ["-std=c11", "-pedantic-errors", "-Wall", "-Wextra", "-Werror"]
NATIVE = b"\r\n" if os.name == "nt" else b"\n"
MARKER = re.compile(r"^<!-- io-example: ([a-z0-9-]+)( --freestanding)? -->\n```cytlus\n(.*?)^```$", re.M | re.S)
EXIT = re.compile(r"\n\n終了コードは([0-9]+)です。")
STREAM = re.compile(r"(?:\n\n)?(標準出力|標準エラー)(は次のとおりです。行末は環境標準の改行です。|のバイト列は次のとおりです。)"
                    r"\n\n```text\n(.*?)\n```", re.S)
REJECTED = re.compile(r"\n\n```text\n(error: .*?)\n```", re.S)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def expected_bytes(kind, text):
    if kind.startswith("のバイト列"):
        return bytes(int(byte, 16) for byte in text.split())
    return b"".join(line.encode("utf-8") + NATIVE for line in text.split("\n"))


def read_examples(document):
    text = document.read_text(encoding="utf-8")
    found = list(MARKER.finditer(text))
    require(len(found) == text.count("<!-- io-example:"), f"{document.name}: malformed io-example marker")
    examples = []
    for match in found:
        name, freestanding, source = match[1], bool(match[2]), match[3]
        rest = text[match.end():]
        rejected = REJECTED.match(rest)
        if rejected:
            examples.append({"name": name, "freestanding": freestanding, "source": source,
                             "diagnostics": rejected[1] + "\n"})
            continue
        require(not freestanding, f"{name}: freestanding examples must be rejected")
        exit_code = EXIT.match(rest)
        require(exit_code is not None, f"{name}: missing exit code or diagnostics")
        streams = {}
        position = exit_code.end()
        while stream := STREAM.match(rest, position):
            label = "stdout" if stream[1] == "標準出力" else "stderr"
            require(label not in streams, f"{name}: {stream[1]} is shown twice")
            streams[label] = expected_bytes(stream[2], stream[3])
            position = stream.end()
        examples.append({"name": name, "freestanding": False, "source": source, "exit": int(exit_code[1]),
                         "stdout": streams.get("stdout", b""), "stderr": streams.get("stderr", b"")})
    return examples


def main():
    subprocess.run(["cargo", "build", "--quiet"], cwd=ROOT, check=True)
    compiler = ROOT / ("target/debug/cytlusc.exe" if os.name == "nt" else "target/debug/cytlusc")
    tools = {}
    for name in ("gcc", "clang"):
        executable = shutil.which(name)
        require(executable is not None, f"{name}: executable not found on PATH")
        tools[name] = Path(executable).resolve()
    out = ROOT / "target/test-logs/io-docs" / datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    out.mkdir(parents=True)

    examples = [example for document in DOCUMENTS for example in read_examples(document)]
    names = [example["name"] for example in examples]
    require(len(names) == len(set(names)), "io-example names must be unique")
    hello = next((example for example in examples if example["name"] == HELLO_EXAMPLE), None)
    require(hello is not None, f"{HELLO_EXAMPLE}: missing example")
    require(HELLO.read_bytes() == hello["source"].encode("utf-8"),
            f"{HELLO.relative_to(ROOT).as_posix()} differs from the {HELLO_EXAMPLE} example")

    results = []
    for example in examples:
        directory = out / example["name"]
        directory.mkdir()
        (directory / "main.cyt").write_text(example["source"], encoding="utf-8", newline="\n")
        flags = ["--freestanding"] if example["freestanding"] else []
        transpile = subprocess.run([compiler, *flags, "main.cyt"], cwd=directory, capture_output=True, timeout=60)
        (directory / "transpile.stderr").write_bytes(transpile.stderr)
        if "diagnostics" in example:
            stderr = transpile.stderr.decode("utf-8").replace("\r\n", "\n").rstrip("\n") + "\n"
            require(transpile.returncode == 1 and not transpile.stdout and stderr == example["diagnostics"],
                    f"{example['name']}: expected rejection\n{example['diagnostics']}got exit "
                    f"{transpile.returncode}\n{stderr}")
            results.append({"example": example["name"], "rejected": True})
            continue
        require(transpile.returncode == 0 and transpile.stdout and not transpile.stderr,
                f"{example['name']}: transpilation failed: {transpile.stderr!r}")
        (directory / "main.c").write_bytes(transpile.stdout)
        for cc, executable in tools.items():
            # MSYS2 cc1 exits silently unless the compiler's own directory leads PATH.
            env = dict(os.environ, PATH=str(executable.parent) + os.pathsep + os.environ.get("PATH", ""))
            program = directory / (cc + (".exe" if os.name == "nt" else ""))
            built = subprocess.run([executable, *WARNINGS, "main.c", "-o", program], cwd=directory,
                                   capture_output=True, env=env, timeout=120)
            require(built.returncode == 0 and not built.stderr, f"{example['name']}-{cc}: build failed: {built.stderr!r}")
            run = subprocess.run([program], cwd=directory, capture_output=True, timeout=60)
            (directory / (cc + ".stdout")).write_bytes(run.stdout)
            (directory / (cc + ".stderr")).write_bytes(run.stderr)
            actual = (run.returncode, run.stdout, run.stderr)
            expected = (example["exit"], example["stdout"], example["stderr"])
            require(actual == expected, f"{example['name']}-{cc}: expected {expected!r}, got {actual!r}; logs: {directory}")
            results.append({"example": example["name"], "compiler": cc, "exit": run.returncode})

    (out / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    accepted = sum(1 for example in examples if "exit" in example)
    print(f"PASS io docs: {accepted} accepted examples, {accepted * len(tools)} executions; "
          f"{len(examples) - accepted} rejected examples; {HELLO.name} matches {HELLO_EXAMPLE}; logs: {out}")


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        print(f"FAIL io docs: {error}", file=sys.stderr)
        sys.exit(1)
