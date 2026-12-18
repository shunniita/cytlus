"""Check the io examples in docs/LANGUAGE_SPEC.md and docs/TRAITS.md, and examples/hello.cyt.

Each `<!-- io-example: NAME -->` block (optionally `NAME --freestanding`) is followed either by
the documented rejection (a text block with the exact diagnostics) or by its exit code and the
expected standard output and standard error. An optional standard input byte block
is sent verbatim; all other examples receive empty input (EOF). Accepted examples run in the hosted profile with
the native compiler matrix; a stream the document does not show must be empty.
"""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import sys

import matrix
import run

ROOT = Path(__file__).resolve().parents[2]
DOCUMENTS = [ROOT / "docs/LANGUAGE_SPEC.md", ROOT / "docs/TRAITS.md"]
HELLO = ROOT / "examples/hello.cyt"
HELLO_EXAMPLE = "io-hello"
EXPECTED_ACCEPTED_EXAMPLES = 15
EXPECTED_REJECTED_EXAMPLES = 4
NATIVE = b"\r\n" if os.name == "nt" else b"\n"
MARKER = re.compile(r"^<!-- io-example: ([a-z0-9-]+)( --freestanding)? -->\n```cytlus\n(.*?)^```$", re.M | re.S)
EXIT = re.compile(r"\n\n終了コードは([0-9]+)です。")
INPUT = re.compile(r"標準入力のバイト列は次のとおりです。\n\n```text\n(.*?)\n```", re.S)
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
        position = exit_code.end()
        stdin = b""
        if given := INPUT.match(rest, position):
            stdin = expected_bytes("のバイト列", given[1])
            position = given.end()
        streams = {}
        while stream := STREAM.match(rest, position):
            label = "stdout" if stream[1] == "標準出力" else "stderr"
            require(label not in streams, f"{name}: {stream[1]} is shown twice")
            streams[label] = expected_bytes(stream[2], stream[3])
            position = stream.end()
        examples.append({"name": name, "freestanding": False, "source": source, "exit": int(exit_code[1]),
                         "stdin": stdin, "stdout": streams.get("stdout", b""), "stderr": streams.get("stderr", b"")})
    return examples


def check_example(example, exe, execute):
    proc = execute([exe], label=example["name"], cwd=Path(exe).parent, timeout=60,
                   input=example.get("stdin", b""))
    actual = proc.returncode, proc.stdout, proc.stderr
    expected = example["exit"], example["stdout"], example["stderr"]
    require(actual == expected, f"{example['name']}: expected {expected!r}, got {actual!r}")


def main(out=None):
    compiler = run.build_cytlusc()
    out = out or ROOT / "target/test-logs/io-docs" / datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    out.mkdir(parents=True)

    examples = [example for document in DOCUMENTS for example in read_examples(document)]
    names = [example["name"] for example in examples]
    require(len(names) == len(set(names)), "io-example names must be unique")
    hello = next((example for example in examples if example["name"] == HELLO_EXAMPLE), None)
    require(hello is not None, f"{HELLO_EXAMPLE}: missing example")
    require(HELLO.read_bytes() == hello["source"].encode("utf-8"),
            f"{HELLO.relative_to(ROOT).as_posix()} differs from the {HELLO_EXAMPLE} example")

    for name in ("echo", "sum"):
        example = next((item for item in examples if item["name"] == "io-input-" + name), None)
        fixture = ROOT / "tests/io_input" / (name + ".cyt")
        require(example is not None and fixture.read_bytes() == example["source"].encode("utf-8"),
                f"{fixture.relative_to(ROOT)} differs from the documented example")

    results = []
    for example in examples:
        directory = out / example["name"]
        directory.mkdir()
        (directory / "main.cyt").write_text(example["source"], encoding="utf-8", newline="\n")
        flags = ["--freestanding"] if example["freestanding"] else []
        transpile = matrix.transpile(directory, compiler, "main.cyt", flags, output="main.c", check=False)
        if "diagnostics" in example:
            stderr = transpile.stderr.decode("utf-8").replace("\r\n", "\n").rstrip("\n") + "\n"
            require(transpile.returncode == 1 and not transpile.stdout and stderr == example["diagnostics"],
                    f"{example['name']}: expected rejection\n{example['diagnostics']}got exit "
                    f"{transpile.returncode}\n{stderr}")
            results.append({"example": example["name"], "rejected": True})
            continue
        require(transpile.returncode == 0 and transpile.stdout and not transpile.stderr,
                f"{example['name']}: transpilation failed: {transpile.stderr!r}")
        counts = matrix.verify(directory, lambda exe, execute: check_example(example, exe, execute),
                               1, source="main.c")
        results.append({"example": example["name"], "configurations": counts})

    accepted = sum(1 for example in examples if "exit" in example)
    require(accepted == EXPECTED_ACCEPTED_EXAMPLES and
            len(results) == EXPECTED_ACCEPTED_EXAMPLES + EXPECTED_REJECTED_EXAMPLES,
            "expected 15 accepted and 4 rejected examples")
    (out / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"PASS io docs: {accepted} accepted examples, {accepted * len(matrix.configurations())} executions; "
          f"{len(examples) - accepted} rejected examples; {HELLO.name} matches {HELLO_EXAMPLE}; logs: {out}")
    return results


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        print(f"FAIL io docs: {error}", file=sys.stderr)
        sys.exit(1)
