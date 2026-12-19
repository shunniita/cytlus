"""Freeze the start-version observations that tests/char_type/compat.py compares against.

Run once with a compiler built from the start commit; the stored result is never regenerated from
an implementation build:

    python3 tests/char_type/freeze_baseline.py <start-compiler> <repo-root>
"""

import gzip
import importlib.util
import json
import re
import subprocess
import sys
from itertools import product
from pathlib import Path

START = "79a00d597bf07f6c4e24bb8270b4b261ef7ce3be"
COMPAT = Path("tests/char_type/compat")
PROFILES = ["hosted", "freestanding"]
PATH_OK = re.compile(r"(?:examples|tests)/(?:[a-zA-Z0-9_.-]+/)*[a-zA-Z0-9_.-]+\.(?:cyt|c)")
DOC_FENCE = re.compile(r"^```cytlus\n(.*?)^```[ \t]*$", re.S | re.M)
NAME_PROBES = ("char_name_struct", "char_name_enum", "char_name_generic")


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(path.parent))
    spec.loader.exec_module(module)
    return module


def git(root, *arguments):
    return subprocess.check_output(["git", *arguments], cwd=root)


def hashes_for(compat, data):
    if b"\r" in data:
        return [compat.digest(data)]
    return [compat.digest(data), compat.digest(data.replace(b"\n", b"\r\n"))]


def diagnostics(stderr):
    pattern = rb"^(?:error|warning): (.*)\n --> .*?:(\d+):(\d+)"
    return [(m[1].decode(), int(m[2]), int(m[3])) for m in re.finditer(pattern, stderr, re.M)]


def doc_examples(root):
    """Multi-file examples that the tagged-union and generic-type checkers wire from marked blocks."""
    marked = re.compile(r"<!-- (?:tu|gt)-example: ([a-z0-9_]+) -->\s*```cytlus\n(.*?)^```[ \t]*$", re.S | re.M)
    blocks = {}
    for document in ("TAGGED_UNIONS", "LANGUAGE_SPEC", "GENERIC_TYPES"):
        text = git(root, "show", f"{START}:docs/{document}.md").decode()
        blocks.update(marked.findall(text))
    guide = git(root, "show", f"{START}:docs/GENERIC_TYPES.md").decode()
    support = re.findall(r"^```c\n(.*?)^```[ \t]*$", guide, re.S | re.M)
    for suite in ("tagged_unions", "generic_types"):
        index = json.loads(git(root, "show", f"{START}:tests/{suite}/examples.json"))
        for example in index["examples"] if isinstance(index, dict) else index:
            files = {name: blocks[block].encode() for name, block in example["files"].items()}
            if example.get("c_support"):
                files["support.c"] = support[0].encode()
            base = f"{COMPAT.as_posix()}/docs/examples/{suite}/{example['id']}"
            yield f"{base}/main.cyt", {f"{base}/{name}": data for name, data in files.items()}


def freeze(compiler, root):
    compat = load("match_patterns_compat", root / "tests/match_patterns/compat.py")
    if (root / COMPAT / "inventory.json.gz").exists():
        raise ValueError("inventory already exists; the baseline is fixed")

    sources = {}
    names = git(root, "ls-tree", "-r", "--name-only", START, "--", "tests", "examples")
    for path in names.decode().splitlines():
        if path.endswith((".cyt", ".c")) and PATH_OK.fullmatch(path):
            sources[path] = git(root, "show", f"{START}:{path}")
    entries = [path for path in sources if path.endswith(".cyt")]

    for document in git(root, "ls-tree", "--name-only", START, "docs/").decode().split() + [
        "README.md", "README.ja.md"
    ]:
        if document.endswith(".md"):
            text = git(root, "show", f"{START}:{document}").decode()
            for index, block in enumerate(DOC_FENCE.findall(text), 1):
                path = f"{COMPAT.as_posix()}/docs/blocks/{Path(document).stem}/{index:03}.cyt"
                sources[path] = block.encode()
                entries.append(path)
    for entry, files in doc_examples(root):
        sources.update(files)
        entries.append(entry)
    for probe in sorted((root / COMPAT / "inputs").glob("*/main.cyt")):
        path = probe.relative_to(root).as_posix()
        sources[path] = probe.read_bytes()
        entries.append(path)

    folded = {}
    for path in sources:
        if folded.setdefault(path.lower(), path) != path:
            raise ValueError(f"paths differ only by case: {folded[path.lower()]} and {path}")
    files = {path: hashes_for(compat, data) for path, data in sources.items()}
    for path, data in sources.items():
        local = root / path
        if not local.is_file():
            local.parent.mkdir(parents=True, exist_ok=True)
            local.write_bytes(data)
    inputs = root / "target/char-type-freeze-inputs"
    compat.stage_inputs(root, files, inputs)
    for path, data in sources.items():
        if (inputs / path).read_bytes() != data:
            raise ValueError(f"checkout differs from the start commit: {path}")

    observations, scrutinee, name_changes = {}, [], []
    for case in product(entries, PROFILES):
        result = compat.run_compiler(compiler, inputs, *case)
        # Generated C and diagnostics on stdout are kept as hashes; stderr text locates diagnostic changes.
        observations[f"{case[0]}|{case[1]}"] = [result[0], compat.digest(result[1]), result[2].decode("utf-8")]
        for message, line, column in diagnostics(result[2]):
            record = {"path": case[0], "profile": case[1], "line": line, "column": column,
                      "old_message": message}
            if message.startswith("`match` scrutinee must be"):
                scrutinee.append(record)
            if "`char`" in message:
                name_changes.append(record)
    for probe in NAME_PROBES:
        path = f"{COMPAT.as_posix()}/inputs/{probe}/main.cyt"
        for profile in PROFILES:
            if observations[f"{path}|{profile}"][0] == 0:
                raise ValueError(f"name probe must be rejected by the start compiler: {path}")

    inventory = {
        "start_commit": START,
        "start_compiler_sha256": compat.digest(compiler.read_bytes()),
        "profiles": PROFILES,
        "files": files,
        "entries": entries,
        "observations": observations,
        "intended_changes": {"match_scrutinee_type_list": scrutinee, "char_reserved_name": name_changes},
    }
    # Gzip keeps the committed size small; mtime=0 makes the bytes reproducible.
    packed = gzip.compress(json.dumps(inventory, separators=(",", ":")).encode(), mtime=0)
    (root / COMPAT / "inventory.json.gz").write_bytes(packed)
    print(f"froze {len(entries)} inputs x {len(PROFILES)} profiles = {len(observations)} observations")


if __name__ == "__main__":
    freeze(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
