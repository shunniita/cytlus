"""Freeze Task 1 inputs from Git and verify embedded sources with the start compiler."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
from tempfile import TemporaryDirectory


START = "3b6eab4b0ff9afc204957746146897c06ea08579"
COMPAT = Path("tests/match_patterns/compat")
PROFILES = ["hosted", "freestanding"]
DIRECT_ENTRIES = """
tests/array_bounds/bounds.cyt
tests/array_value/const_mutation.cyt
tests/array_value/stack_slots.cyt
tests/c_export/nonreturn.cyt
tests/checked_addition/matrix.cyt
tests/checked_division/matrix.cyt
tests/checked_multiplication/matrix.cyt
tests/checked_remainder/matrix.cyt
tests/checked_subtraction_negation/matrix.cyt
tests/defer/defer.cyt
tests/evaluation_order/order.cyt
tests/float/literals.cyt
tests/float/numeric.cyt
tests/float/stop.cyt
tests/generic_functions/accepted.cyt
tests/generic_functions/codegen_order.cyt
tests/generic_functions/codegen_values.cyt
tests/generic_functions/diagnostics/reentry.cyt
tests/generic_functions/diagnostics/request.cyt
tests/generic_functions/diagnostics/unused.cyt
tests/generic_functions/matrix.cyt
tests/generic_functions/modules/main.cyt
tests/generic_functions/modules/rejected_private.cyt
tests/generic_functions/modules/rejected_unreachable.cyt
tests/generic_functions/rejected.cyt
tests/generic_types/matrix.cyt
tests/generic_types/smoke.cyt
tests/moves/moves.cyt
tests/references/references.cyt
tests/repr_c/layout.cyt
tests/standard_option_result/matrix.cyt
tests/tagged_unions/tagged_unions.cyt
""".split()
# run_snapshot.ps1 and run_e2e.ps1 share e2e/cases. The module matrix also compiles flat.cyt.
ENTRY_PATTERN = re.compile(
    r"(?:examples/[^/]+|tests/(?:e2e/cases/[^/]+|freestanding/cases/[^/]+|"
    r"modules/cases/[^/]+/(?:main|flat)|reachability/(?:inputs|freestanding)/[^/]+/main))\.cyt"
)
RUST_STRING = r'r(?P<raw_fence>\#*)"(?P<raw>.*?)"(?P=raw_fence)|"(?P<escaped>(?:\\.|[^"\\])*)"'
STRINGS = re.compile(RUST_STRING, re.S)
CONCAT = re.compile(r'concat!\(\s*((?:(?:r\#*".*?"\#*|"(?:\\.|[^"\\])*")\s*,?\s*)+)\)', re.S)
TEST_SOURCE = re.compile(r"^\s*(?:#\[|(?:pub )?(?:enum|fn|import|struct|move|type)\b)")
MULTI_MODULE = "multi_module_reachability_keeps_enum_and_match_dependencies"
# This checkout retained mixed line endings from before Git's text conversion.
MIXED_CHECKOUT_SHA256 = {
    "tests/references/references.cyt": "55ce3d5b5a12d18f1b05c68062f414e33cd5ee455f36717bc310b511c8c876fd",
}


def git(root, *arguments):
    return subprocess.check_output(["git", *arguments], cwd=root)


def blob(root, path):
    return git(root, "show", f"{START}:{path}")


def add_imports(entry, sources, support):
    for module in re.findall(rb"(?m)^\s*import\s+([A-Za-z_][A-Za-z_0-9]*)\s*;", sources[entry]):
        name = str(PurePosixPath(entry).with_name(module.decode("ascii") + ".cyt"))
        if name != entry and name in sources and name not in support:
            support.add(name)
            add_imports(name, sources, support)


MATCH_START = re.compile(r"match\s*\(")


def rust_text(match):
    if match["raw"] is not None:
        return match["raw"]
    literal = re.sub(r"\\\n[ \t]*", "", match["escaped"])
    return json.loads('"' + literal + '"')


def rust_embedded(root, compiler, output):
    matches = git(root, "grep", "-l", "-E", r"match[[:space:]]*\(", START, "--", "*.rs").decode().splitlines()
    with TemporaryDirectory() as temporary:
        probe = Path(temporary)
        for match in sorted(matches):
            _, path = match.split(":", 1)
            if not path.startswith(("tests/", "src/")):
                continue
            rust = blob(root, path).decode("utf-8")
            sources = []
            if MULTI_MODULE in rust:
                body = rust.split(f"fn {MULTI_MODULE}()", 1)[1].split("#[test]", 1)[0]
                modules = re.findall(r'sources\.add_file\(\s*"([^"]+)",\s*(r\#".*?"\#|"(?:\\.|[^"\\])*")\s*,\s*\);', body, re.S)
                if len(modules) != 2:
                    raise ValueError(f"missing multi-module source in {path}")
                label = f"L{rust[:rust.index(f'fn {MULTI_MODULE}()')].count(chr(10)) + 1}"
                sources.append((label, {
                    name: rust_text(STRINGS.fullmatch(value)) for name, value in modules
                }))
            if path == "src/semantic/generic_types/functions/tests.rs":
                library = re.search(r'let library = ("pub struct A \{\} pub fn id.*?");', rust)
                prefix = re.search(r'let prefix = ("enum Maybe<U> [^"]+");', rust)
                pattern = re.search(r'"\{prefix\} fn f<T>\(o: Maybe<T>\).*?"', rust)
                expanded = (
                    rust_text(STRINGS.fullmatch(pattern[0]))
                    .replace("{prefix}", rust_text(STRINGS.fullmatch(prefix[1])))
                    .replace("{{", "{").replace("}}", "}")
                )
                line = rust.count("\n", 0, pattern.start()) + 1
                sources.append((f"L{line}", {"main.cyt": expanded}))
            for concat in CONCAT.finditer(rust):
                if MATCH_START.search(concat[0]):
                    line = rust.count("\n", 0, concat.start()) + 1
                    files = {"main.cyt": "".join(map(rust_text, STRINGS.finditer(concat[1])))}
                    if files["main.cyt"].startswith("import library; import std; "):
                        files["library.cyt"] = rust_text(STRINGS.fullmatch(library[1]))
                    sources.append((f"L{line}", files))
            for literal in STRINGS.finditer(rust):
                if not MATCH_START.search(literal[0]):
                    continue
                # A format! template, not a Cytlus source; rust_text cannot decode its escapes.
                if (path, rust.count("\n", 0, literal.start()) + 1) == ("src/checked_operations.rs", 232):
                    continue
                text = rust_text(literal)
                if TEST_SOURCE.match(text) and not re.match(r"\s*pub\s+enum Kind\b", text):
                    line = rust.count("\n", 0, literal.start()) + 1
                    sources.append((f"L{line}", {"main.cyt": text}))
            for label, files in sources:
                if not TEST_SOURCE.match(files["main.cyt"]):
                    continue
                folder = probe / label
                folder.mkdir(exist_ok=True)
                for name, value in files.items():
                    (folder / name).write_bytes(value.encode("utf-8"))
                accepted = False
                for flags in ([], ["--freestanding"]):
                    result = subprocess.run(
                        [compiler, *flags, "main.cyt"], cwd=folder, capture_output=True, timeout=30
                    )
                    if result.returncode not in (0, 1):
                        raise ValueError(f"start compiler failed while checking {path}:{label}")
                    accepted |= result.returncode == 0
                for name in files:
                    (folder / name).unlink()
                if accepted:
                    directory = COMPAT / "embedded" / Path(path).with_suffix("") / label
                    yield write_fixture(output, directory, files)


def write_fixture(output, directory, files):
    stored = []
    for name, source in files.items():
        if not re.fullmatch(r"[a-z0-9_]+\.(?:cyt|c)", name):
            raise ValueError(f"invalid example source name: {name}")
        path = directory / name
        data = source.encode("utf-8")
        (output / path).parent.mkdir(parents=True, exist_ok=True)
        (output / path).write_bytes(data)
        stored.append((path.as_posix(), data))
    entry = (directory / "main.cyt").as_posix()
    return entry, dict(stored)


def doc_examples(root, output):
    for suite, marker in (("tagged_unions", "tu"), ("generic_types", "gt")):
        index = json.loads(blob(root, f"tests/{suite}/examples.json"))
        if isinstance(index, dict):
            document = index["document"]
            index = index["examples"]
        else:
            document = "docs/GENERIC_TYPES.md"
        guide = blob(root, document).decode("utf-8")
        blocks = dict(re.findall(
            rf"<!-- {marker}-example: ([a-z0-9_]+) -->\s*\x60{{3}}cytlus\n(.*?)^\x60{{3}}[ \t]*$",
            guide, re.S | re.M,
        ))
        for example in index:
            files = {name: blocks[block] for name, block in example["files"].items()}
            if example.get("c_support"):
                support, = re.findall(r"^\x60{3}c\n(.*?)^\x60{3}[ \t]*$", guide, re.S | re.M)
                files["support.c"] = support
            yield write_fixture(output, COMPAT / "docs" / suite / example["id"], files)


def freeze(root, start_compiler, output):
    if (output / COMPAT / "inventory.json").exists():
        raise ValueError("choose a fresh output directory to preserve the fixed inventory")
    tracked = git(root, "ls-tree", "-r", "--name-only", START, "--", "tests", "examples")
    paths = [path for path in tracked.decode("utf-8").splitlines() if path.endswith(".cyt")]
    sources = {path: blob(root, path) for path in paths}
    entries = {}
    hashes = {}
    for entry in sorted({path for path in paths if ENTRY_PATTERN.fullmatch(path)} | set(DIRECT_ENTRIES)):
        support = set()
        add_imports(entry, sources, support)
        support.discard(entry)
        entries[entry] = sorted(support)

    used = sorted({path for entry, support in entries.items() for path in (entry, *support)})
    for path in used:
        data = sources[path]
        hashes[path] = [sha256(data).hexdigest()]
        _, _, eol = git(root, "check-attr", "eol", "--", path).decode().strip().rpartition(": ")
        if eol != "lf" and b"\r" not in data and b"\n" in data:
            hashes[path].append(sha256(data.replace(b"\n", b"\r\n")).hexdigest())
        if path in MIXED_CHECKOUT_SHA256:
            hashes[path].append(MIXED_CHECKOUT_SHA256[path])

    for group in (doc_examples(root, output), rust_embedded(root, start_compiler, output)):
        for entry, files in group:
            entries[entry] = sorted(files.keys() - {entry})
            for path, data in files.items():
                hashes[path] = [sha256(data).hexdigest()]
                if b"\n" in data:
                    hashes[path].append(sha256(data.replace(b"\n", b"\r\n")).hexdigest())

    inventory = {
        "start_commit": START,
        "start_compiler_sha256": sha256(start_compiler.read_bytes()).hexdigest(),
        "profiles": PROFILES,
        "entries": dict(sorted(entries.items())),
        "files": dict(sorted(hashes.items())),
        "expected_changes": [],
    }
    (output / COMPAT / "inventory.json").write_bytes(
        (json.dumps(inventory, indent=2) + "\n").encode("utf-8")
    )
    print(f"Frozen {len(entries)} entries, {len(hashes)} files, {len(PROFILES)} profiles")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Cytlus checkout containing the start commit")
    parser.add_argument("output", type=Path, help="fresh directory for the generated inventory")
    args = parser.parse_args()
    root = args.root.resolve()
    start = root / "target/wt-mp-base"
    if git(start, "rev-parse", "HEAD").decode().strip() != START:
        raise ValueError(f"expected start worktree at {START}: {start}")
    executable = start / ("target/debug/cytlusc.exe" if os.name == "nt" else "target/debug/cytlusc")
    freeze(root, executable, args.output)
