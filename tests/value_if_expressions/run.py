"""Run value-if examples through the CLI, GCC and Clang."""

import argparse
from datetime import datetime, timezone
from pathlib import Path
import re
import shutil
import sys

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
GUIDE = ROOT / "docs/LANGUAGE_SPEC.md"
BASELINE = ROOT / ".kiro/specs/value-if-expressions/verification"
HARNESS = ROOT / "tests/postfix_propagation/task5_1/harness.c"
sys.path.insert(0, str(ROOT / "tests/postfix_propagation"))
from docs import check_success
from run_integration import check_rejection, digest, run, runtime_suite, save

PROGRAMS = ("order", "bindings", "cleanup", "pure", "callable", "aggregates", "access")
VALID = {"price": (120, 80), "fee": (110, 80)}
INVALID = {
    "statements": ("expected `}` after the value-if branch expression, found `;`", "; 12", 1),
    "types": ("expected `u8`, found `i32`", "2 }", 1),
    "scope": ("undefined variable `count`", "count", 5),
}


def guide_examples():
    text = GUIDE.read_text(encoding="utf-8")
    section = text.split("### 値を返す `if`\n", 1)[1].split("\n### ", 1)[0]
    found = re.findall(r"^<!-- value-if-example: ([a-z]+) -->\n```cytlus\n(.*?)^```$", section, re.S | re.M)
    expected = VALID.keys() | INVALID.keys()
    if (len(found) != len(expected) or set(dict(found)) != expected
            or section.count("<!-- value-if-example:") != len(found)
            or len(re.findall(r"^```cytlus$", section, re.M)) != len(found)):
        raise ValueError("value-if documentation example inventory changed")
    return dict(found)


def check_guide(compiler, compilers, folder):
    examples = guide_examples()
    runs = rejections = 0
    for name, outcomes in VALID.items():
        source = examples[name]
        if source.count("(true") != 1:
            raise ValueError(f"{name}: expected a unique documented input")
        for argument, expected in zip(("true", "false"), outcomes):
            case = folder / f"{name}-{argument}"
            case.mkdir()
            path = case / "main.cyt"
            path.write_text(source.replace("(true", "(" + argument), encoding="utf-8")
            runs += check_success(case, compiler, compilers, path, expected, standard="c99")
    for name, (message, needle, width) in INVALID.items():
        case = folder / name
        case.mkdir()
        path = case / "main.cyt"
        path.write_text(examples[name], encoding="utf-8")
        for profile in ("hosted", "freestanding"):
            flags = ["--freestanding"] if profile == "freestanding" else []
            result = run([compiler, *flags, path], case, profile, expected_exit=1)
            check_rejection(result, dict(name=name, message=message, needle=needle, span=width), path)
            rejections += 1
    return {"guide_executions": runs, "positioned_rejections": rejections}


def verify(args, folder):
    compiler = args.compiler.resolve(strict=True)
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        raise RuntimeError("requires both GCC and Clang")
    sources = [(name, HERE / (name + ".cyt"), HERE / (name + ".json")) for name in PROGRAMS]
    sources.append(("initial-spec", BASELINE / "let-in.cyt", BASELINE / "cases.json"))
    paths = [compiler, GUIDE, HARNESS, Path(__file__), ROOT / "tests/result_errdefer/run_integration.py",
             ROOT / "tests/postfix_propagation/docs.py", ROOT / "tests/e2e/c23_reserved_name_probe.h"]
    paths.extend(path for _, src, cases in sources for path in (src, cases))
    hashes = {path: digest(path) for path in paths}
    save(folder / "inputs.json", {str(path): checksum for path, checksum in hashes.items()})
    counts = {}
    for name, src, cases in sources:
        counts[name] = runtime_suite(args, folder / name, compiler, compilers, src, HARNESS, cases, standard="c99")
    counts.update(check_guide(compiler, compilers, folder))
    if any(digest(path) != checksum for path, checksum in hashes.items()):
        raise RuntimeError("inputs changed during execution")
    save(folder / "counts.json", counts)
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--negative-control", choices=("stdout",))
    args = parser.parse_args()
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    folder = ROOT / "target/test-logs/value-if-expressions" / stamp
    folder.mkdir(parents=True)
    print(verify(args, folder), "logs=" + str(folder))
