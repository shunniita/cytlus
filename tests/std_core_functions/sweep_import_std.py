"""Compare the start and current CLIs after adding a bundled std import."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory


sys.dont_write_bytecode = True
sys.path.append(str(Path(__file__).resolve().parents[1] / "match_patterns"))
from freeze_inventory import CONCAT, STRINGS, rust_text


ROOT = Path(__file__).resolve().parents[2]
FIXED = ROOT / "tests/std_core_functions/compat/declaration_errors"
PREFIX = b"import std;\n"
PROFILES = {"hosted": [], "freestanding": ["--freestanding"]}
FIELDS = ("exit_code", "stdout", "stderr")
TRIVIA = re.compile(rb'/\*.*?\*/|//[^\r\n]*|b?"(?:\\.|[^"\\])*"', re.S)
STD_IMPORT = re.compile(rb"\bimport\s+std\s*;")
DECLARATION = re.compile(r"^\s*(?:#\[|(?:pub |move |const |extern |export )*(?:fn|import|struct|enum|impl|trait|const)\b)")
DOC_BLOCK = re.compile(rb"^\x60{3}(?:cytlus|cyt)[ \t]*\r?\n(.*?)^\x60{3}[ \t]*\r?$", re.M | re.S)


def sources():
    for path in sorted(ROOT.glob("*.cyt")) + sorted(
        path for directory in (".kiro", "docs", "examples", "src", "tests")
        for path in (ROOT / directory).rglob("*.cyt")
    ):
        if path.parent != FIXED:
            yield path.relative_to(ROOT).as_posix(), path.read_bytes()
    for path in sorted(ROOT.glob("*.md")) + sorted(
        path for directory in (".kiro", "docs") for path in (ROOT / directory).rglob("*.md")
    ):
        data = path.read_bytes()
        for match in DOC_BLOCK.finditer(data):
            line = data.count(b"\n", 0, match.start()) + 1
            yield f"{path.relative_to(ROOT).as_posix()}:{line}", match[1]
    for path in sorted(path for directory in ("src", "tests")
                       for path in (ROOT / directory).rglob("*.rs")):
        data = path.read_text(encoding="utf-8")
        literals = ((match, [match]) for match in STRINGS.finditer(data))
        concats = ((match, STRINGS.finditer(match[1])) for match in CONCAT.finditer(data))
        for match, parts in (*literals, *concats):
            if not DECLARATION.match(match[0][match[0].find('"') + 1:]):
                continue
            try:
                source = "".join(map(rust_text, parts)).encode("utf-8")
            except (ValueError, UnicodeError):
                continue
            line = data.count("\n", 0, match.start()) + 1
            yield f"{path.relative_to(ROOT).as_posix()}:{line}", source


def run(executable, directory, profile):
    result = subprocess.run(
        [executable, *PROFILES[profile], "main.cyt"],
        cwd=directory, capture_output=True, timeout=30,
    )
    return result.returncode, result.stdout, result.stderr


def changed_fields(start, current):
    return [field for field, old, new in zip(FIELDS, start, current, strict=True) if old != new]


def save_result(folder, result):
    folder.mkdir(parents=True)
    code, stdout, stderr = result
    (folder / "exit.txt").write_text(f"{code}\n", encoding="ascii")
    (folder / "stdout.log").write_bytes(stdout)
    (folder / "stderr.log").write_bytes(stderr)


def sweep(start, current, run_dir):
    for executable in (start, current):
        if not executable.is_file():
            raise ValueError(f"missing compiler: {executable}")
    run_dir.mkdir(parents=True)
    candidates = {}
    for label, source in sources():
        if not STD_IMPORT.search(TRIVIA.sub(b" ", source)):
            candidates.setdefault(source, []).append(label)
    inventory = json.loads(FIXED.with_name("inventory.json").read_text(encoding="utf-8"))
    fixed = [((ROOT / entry).read_bytes(), [entry]) for entry in sorted(inventory["entries"])
             if (ROOT / entry).parent == FIXED]
    if not candidates or not fixed:
        raise ValueError("missing sweep corpus or fixed inputs")
    selected = {"hosted": 0, "freestanding": 0}
    inputs = 0
    start_failures = []
    differences = []
    with TemporaryDirectory(dir=run_dir) as temporary:
        directory = Path(temporary)
        main = directory / "main.cyt"
        for source, labels in candidates.items():
            main.write_bytes(source)
            exits = {profile: run(start, directory, profile)[0] for profile in PROFILES}
            if set(exits.values()) - {0, 1}:
                start_failures.append(dict(inputs=labels, exits=exits))
            if 0 not in exits.values():
                continue
            inputs += 1
            for profile, code in exits.items():
                selected[profile] += code == 0
            compare(start, current, directory, PREFIX + source, labels, run_dir, differences)
        for source, labels in fixed:
            compare(start, current, directory, source, labels, run_dir, differences)
    summary = {
        "distinct_candidates": len(candidates),
        "accepted_inputs": inputs,
        "accepted_without_std_by_profile": selected,
        "abnormal_start_exits_without_std": start_failures,
        "fixed_inputs": len(fixed),
        "comparisons": (inputs + len(fixed)) * len(PROFILES),
        "differences": differences,
    }
    (run_dir / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"{inputs} accepted inputs + {len(fixed)} fixed inputs, "
          f"{summary['comparisons']} comparisons, {len(differences)} differences")
    return bool(differences)


def compare(start, current, directory, source, labels, run_dir, differences):
    (directory / "main.cyt").write_bytes(source)
    for profile in PROFILES:
        old, new = (run(executable, directory, profile) for executable in (start, current))
        fields = changed_fields(old, new)
        if fields:
            folder = run_dir / f"diff-{len(differences) + 1}"
            save_result(folder / "start", old)
            save_result(folder / "current", new)
            (folder / "main.cyt").write_bytes(source)
            differences.append(dict(inputs=labels, profile=profile, fields=fields, directory=folder.name))
            print(f"{folder.name} [{profile}] {', '.join(fields)}: {', '.join(labels)}", flush=True)
        elif old[0] not in (0, 1):
            raise ValueError(f"both compilers failed on {labels} [{profile}]: exit {old[0]}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--start", required=True, type=Path)
    parser.add_argument("--current", required=True, type=Path)
    parser.add_argument("--run-dir", required=True, type=Path)
    args = parser.parse_args()
    original = (0, b"c", b"")
    assert changed_fields(original, original) == []
    assert changed_fields(original, (1, b"c", b"")) == ["exit_code"]
    assert changed_fields(original, (0, b"d", b"")) == ["stdout"]
    assert changed_fields(original, (0, b"c", b"error")) == ["stderr"]
    sys.exit(sweep(args.start.resolve(), args.current.resolve(), args.run_dir.resolve()))
