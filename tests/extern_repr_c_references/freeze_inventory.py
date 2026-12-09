"""Collect the Req 4.4 corpus from the existing detached start checkout."""

import argparse
from collections import Counter
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import runpy
import shutil
import subprocess
import sys

from compat import COMPAT, HERE, ROOT, START, digest, save, validate_path

_match_patterns = runpy.run_path(str(ROOT / "tests/match_patterns/freeze_inventory.py"))
CONCAT = _match_patterns["CONCAT"]
DIRECT_ENTRIES = _match_patterns["DIRECT_ENTRIES"]
ENTRY_PATTERN = _match_patterns["ENTRY_PATTERN"]
STRINGS = _match_patterns["STRINGS"]
add_imports = _match_patterns["add_imports"]
git = _match_patterns["git"]
rust_text = _match_patterns["rust_text"]
write_fixture = _match_patterns["write_fixture"]

REQUIRED_RUST = """
extern_c_functions extern_scalar_references c_export_functions repr_c_structs
second_class_references c_names diagnostics freestanding_profile move_types
tagged_unions_contract modules generic_function_modules generic_types_contract
""".split()
BOUNDARY = r'\bextern\s+(?:\\)?"C(?:\\)?"'
C_DECLARATION = re.compile(r'\bextern\s+"C"\s+fn\s+\w+(?:\s*<[^>]*>)?\s*\(([^)]*)\)')
STRUCTURE = re.compile(
    r'(?:#\s*\[\s*repr\s*\(\s*C\s*\)\s*\]\s*)(?:#\s*\[[^\]]*\]\s*)*'
    r'(?:pub\s+)?struct\s+(\w+)'
)
REFERENCE = re.compile(r':\s*&\s*(?:mut\s+)?((?:\w+\.)?\w+)')
CYTLUS_FENCE = re.compile(r"(?m)^([ \t]*)(\x60{3,}|~{3,})[ \t]*(?:cytlus|cyt|cyan)\b[^\n]*\n"
                          r"(.*?)^\1\2[ \t]*$", re.S)
LINE_COMMENT = re.compile(r'//[^\n]*|/\*.*?\*/', re.S)
ITEM = re.compile(r"^\s*(?:pub\s+)?(?:#\[|(?:const|extern|enum|fn|import|struct|trait|impl|move|type)\b)")
DECLARATION = re.compile(r"\b(?:fn|struct|enum|trait)\s+\w+")
RUST_CODE = re.compile(
    rf'(?P<string>{STRINGS.pattern})|//[^\n]*|/\*.*?\*/'
    r'|(?P<replace>\b(?:std::process::)?Command::new\(env!\("CARGO_BIN_EXE_cytlusc"\)\)'
    r'|\bCommand::new\("python"\)'
    r'|\b(?:cytlus::lexer::)?Lexer::new\b|\bcytlus::|\benv!\("CARGO_MANIFEST_DIR"\)'
    r'|\benv!\("CARGO_BIN_EXE_cytlusc"\))',
    re.S,
)
REPLACEMENTS = {
    "cytlus::": "crate::capture::",
    "cytlus::lexer::Lexer::new": "crate::capture::lexer",
    "Lexer::new": "crate::capture::lexer",
    'Command::new(env!("CARGO_BIN_EXE_cytlusc"))': "crate::capture::Cli::new()",
    'std::process::Command::new(env!("CARGO_BIN_EXE_cytlusc"))': "crate::capture::Cli::new()",
    'Command::new("python")': 'Command::new(env!("FREEZE_PYTHON"))',
    'env!("CARGO_MANIFEST_DIR")': 'env!("FREEZE_START")',
    'env!("CARGO_BIN_EXE_cytlusc")': 'env!("FREEZE_CLI")',
}
EXCLUDED_PROGRAMS = {
    "case_folded_root_cycle_reports_the_closing_import":
        "独自の ModuleSource による大小文字を区別しない読込と読込回数を検証する。",
}


def tracked(start):
    paths = git(start, "ls-files", "-z").decode().split("\0")[:-1]
    chosen = [p for p in paths if p.endswith((".cyt", ".rs", ".md", "/examples.json"))
              and not p.startswith("chat_log/")]
    args = "".join(f"HEAD:{p}\n" for p in chosen).encode()
    raw = subprocess.check_output(["git", "cat-file", "--batch"], input=args, cwd=start)
    result = {}
    offset = 0
    for path in chosen:
        end = raw.index(b"\n", offset)
        _, kind, length = raw[offset:end].split()
        if kind != b"blob":
            raise ValueError(f"expected a Git blob: {path}")
        offset = end + 1 + int(length)
        result[path] = raw[end + 1:offset]
        offset += 1
    if offset != len(raw):
        raise ValueError("unexpected trailing Git data")
    return result


class Corpus:
    def __init__(self, output):
        self.output = output
        self.entries = []
        self.exclusions = []
        self.payload = {}
        self.reference_parameters = 0

    def exclude(self, origin, reason):
        self.exclusions.append({"origin": origin, "reason": reason})

    def add(self, group, origin, entry, files, *, layout="case"):
        validate_path(entry)
        if entry not in files:
            raise ValueError(f"entry missing from case {origin}: {entry}")
        hashes = {}
        for path, data in sorted(files.items()):
            validate_path(path)
            signature = digest(data)
            self.payload[signature] = data.decode("utf-8")
            hashes[path] = signature

        references, candidates = repr_references(files)
        self.reference_parameters += references
        if candidates:
            raise ValueError(f"review intended difference for {origin}: {candidates}")
        self.entries.append({"group": group, "origin": origin, "entry": entry,
                             "layout": layout, "files": hashes, "comparison": "exact"})

    def finish(self, scope):
        save(self.output / "inventory.json", {
            "start_commit": START, "profiles": ["hosted", "freestanding"],
            "rust_scope": scope, "entries": self.entries, "exclusions": self.exclusions,
            "extern_reference_parameters_scanned": self.reference_parameters,
            "intended_difference_count": 0,
        })
        save(self.output / "sources.json", self.payload)


def imports(text):
    return set(re.findall(r"\bimport\s+([A-Za-z_]\w*)\s*;", LINE_COMMENT.sub("", text)))


def repr_references(files):
    texts = {path: LINE_COMMENT.sub("", data.decode("utf-8")) for path, data in files.items()}
    structs = {path: set(STRUCTURE.findall(text)) for path, text in texts.items()}
    references = 0
    matches = []
    for path, text in texts.items():
        for arguments in C_DECLARATION.findall(text):
            for name in REFERENCE.findall(arguments):
                references += 1
                module, _, ty = name.rpartition(".")
                definition = str(PurePosixPath(path).with_name(module + ".cyt")) if module else path
                if ty in structs.get(definition, ()):
                    matches.append((path, name))
    return references, matches


def static_cases(corpus, blobs):
    sources = {path: data for path, data in blobs.items() if path.endswith(".cyt")}
    dependencies = {path: module_dependencies(path, sources) for path in sources}

    imported = set().union(*dependencies.values())
    entries = {path for path in sources if path not in imported or path in DIRECT_ENTRIES
               or ENTRY_PATTERN.fullmatch(path) or PurePosixPath(path).stem in {"main", "root"}}
    entries.discard("src/stdlib/bytes.cyt")
    corpus.exclude({"path": "src/stdlib/bytes.cyt"},
                   "CLI に組み込まれ、import bytes を使うケースから読み込まれるモジュール。")
    for entry in sorted(entries):
        corpus.add("tracked", {"path": entry}, entry,
                   {path: sources[path] for path in {entry, *dependencies[entry]}}, layout="tree")
    accounted = entries | set().union(*(dependencies[path] for path in entries))
    if sources.keys() - accounted != {"src/stdlib/bytes.cyt"}:
        raise ValueError(f"unassigned tracked inputs: {sources.keys() - accounted}")


def module_dependencies(path, files):
    support = set()
    add_imports(path, files, support)
    pending = [path, *sorted(support)]
    while pending:
        parent = pending.pop()
        for module in imports(files[parent].decode("utf-8")):
            child = str(PurePosixPath(parent).with_name(module + ".cyt"))
            if child != path and child in files and child not in support:
                support.add(child)
                pending.append(child)
    return support - {path}


def load_script(path):
    spec = importlib.util.spec_from_file_location(path.parent.name + "_start_" + path.stem, path)
    script = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(script)
    return script


def marked_examples(blobs, start):
    mappings = {}
    for suite, marker in (("tagged_unions", "tu"), ("generic_types", "gt")):
        index = json.loads(blobs[f"tests/{suite}/examples.json"])
        if isinstance(index, dict):
            path, examples = index["document"], index["examples"]
        else:
            path, examples = "docs/GENERIC_TYPES.md", index
        mappings[path] = (marker, {ex["files"]["main.cyt"]: ex["files"] for ex in examples})
    traits = load_script(start / "tests/traits/docs.py")
    mappings["docs/TRAITS.md"] = ("traits", {
        case: {"main.cyt": case, **files} for case, files in traits.support_files.items()
    })
    return mappings


def document_modules(path, text, blocks, marker, layouts):
    labels, named = {}, {}
    for block in blocks:
        prefix = text[:block.start()]
        label = re.search(rf"<!-- {marker}-example: ([a-z0-9_-]+) -->\s*$", prefix)
        if label:
            labels[label[1]] = block
        file = re.search(r"\x60([a-z]\w*\.cyt)\x60(?:\*\*)?:?\s*$", prefix)
        if file:
            named[block] = file[1]
    groups = {labels[name]: {file: labels[label] for file, label in layout.items()}
              for name, layout in layouts.items()}
    if path == "docs/LANGUAGE_SPEC.md":
        for block, name in named.items():
            modules = imports(block[3]) - {"std", "bytes"}
            if not modules:
                continue
            layout = groups.setdefault(block, {name: block})
            for module in sorted(modules):
                file = module + ".cyt"
                target, = (other for other, filename in named.items() if filename == file)
                layout[file] = target
    support = {part for root, layout in groups.items() for part in layout.values() if part != root}
    return groups, support


def document_case(corpus, origin, entry, files, work):
    program = LINE_COMMENT.sub("", files[entry])
    if not ITEM.match(program) or re.search(r"(?m)^\s*(?:\.\.\.|…)\s*$", program):
        corpus.exclude(origin, "式・文・省略記号を含む説明用の断片。")
        return
    unknown = set().union(*(imports(text) for text in files.values())) - {
        "std", "bytes", *(PurePosixPath(name).stem for name in files)
    }
    if unknown:
        corpus.exclude(origin, "掲載例に補助モジュールの全文がない: " + ", ".join(sorted(unknown)))
        return
    if entry == "main.cyt":
        _, written = write_fixture(work, Path("docs") / str(len(corpus.entries)), files)
        data = {PurePosixPath(name).name: value for name, value in written.items()}
    else:
        data = {name: text.encode("utf-8") for name, text in files.items()}
    corpus.add("docs", origin, entry, data)


def document_cases(corpus, blobs, start, work):
    mappings = marked_examples(blobs, start)
    for path, data in blobs.items():
        if not path.endswith(".md"):
            continue
        text = data.decode("utf-8-sig")
        blocks = list(CYTLUS_FENCE.finditer(text))
        if not blocks:
            continue
        groups, support = document_modules(path, text, blocks, *mappings.get(path, (None, {})))
        locations = {block: text.count("\n", 0, block.start()) + 2 for block in blocks}
        for block in blocks:
            if block in support:
                continue
            layout = groups.get(block, {"main.cyt": block})
            entry = next(name for name, part in layout.items() if part == block)
            origin = {"path": path, "line": locations[block],
                      "blocks": {name: locations[part] for name, part in layout.items()}}
            document_case(corpus, origin, entry, {name: part[3] for name, part in layout.items()}, work)


def instrument(source, start, scratch, path):
    for call in re.finditer(r'(include_str!\(|#\[path\s*=\s*)\s*("(?:\\.|[^"\\])*")\s*[)\]]', source):
        name = rust_text(STRINGS.fullmatch(call[2]))
        relative = Path(path).parent / name
        dst = scratch / relative
        dst.parent.mkdir(parents=True, exist_ok=True)
        data = (start / relative).read_bytes()
        if call[1].startswith("#"):
            data = instrument(data.decode("utf-8"), start, scratch, relative).encode("utf-8")
        dst.write_bytes(data)
    return RUST_CODE.sub(lambda match: REPLACEMENTS.get(match["replace"], match[0]), source)


def run_logged(command, work, label, *, cwd, env=None, timeout=300, expected_exit=0):
    result = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=timeout)
    (work / f"{label}.out").write_bytes(result.stdout)
    (work / f"{label}.err").write_bytes(result.stderr)
    save(work / f"{label}.json", {"argv": list(map(str, command)), "cwd": str(cwd),
                                 "exit": result.returncode})
    if result.returncode != expected_exit:
        raise ValueError(f"{label}: exit {result.returncode}, expected {expected_exit}: {work}")
    return result.stdout


def rust_capture(start, executable, work, blobs, selected):
    scratch = work / "r"
    (scratch / "tests").mkdir(parents=True)
    (scratch / "Cargo.toml").write_text(
        '[package]\nname = "freeze-cytlus-inputs"\nversion = "0.0.0"\nedition = "2024"\n'
        '[dependencies]\ncytlus = {path = ' + json.dumps(start.as_posix()) + '}\n'
        '[[test]]\nname = "inputs"\npath = "inputs.rs"\n', encoding="utf-8",
    )
    (scratch / "capture.rs").write_bytes((HERE / "capture.rs").read_bytes())
    modules = ["mod capture;"]
    for path in selected:
        source = blobs[path].decode("utf-8")
        (scratch / path).write_bytes(instrument(source, start, scratch, path).encode())
        modules.append(f'#[path = "{path}"] mod {Path(path).stem};')
    (scratch / "inputs.rs").write_text("\n".join(modules), encoding="utf-8")
    output = run_logged(
        ["cargo", "test", "--offline", "--manifest-path", scratch / "Cargo.toml",
         "--target-dir", work / "b", "--test", "inputs", "--", "--nocapture", "--test-threads=1"],
        work, "rust", cwd=start,
        env=dict(os.environ, FREEZE_START=str(start), FREEZE_CLI=str(executable),
                 FREEZE_PYTHON=sys.executable),
    )
    return parse_rust_capture(output)


def parse_rust_capture(output):
    for line in output.decode("utf-8").splitlines():
        if not line.startswith("@@freeze\t"):
            continue
        _, kind, suite_test, path, site, name, *pairs = line.split("\t")
        _, _, test = suite_test.partition("::")
        yield kind, path.replace("\\", "/"), test, int(site), name, {
            path: bytes.fromhex(data) for path, data in zip(pairs[::2], pairs[1::2], strict=True)
        }


def literal_sites(source):
    literals = []
    for concat in CONCAT.finditer(source):
        try:
            value = "".join(map(rust_text, STRINGS.finditer(concat[1])))
        except ValueError:
            continue
        literals.append((source.count("\n", 0, concat.start()) + 1, "concat!", value))
    for literal in RUST_CODE.finditer(source):
        if literal["string"] is None:
            continue
        try:
            value = rust_text(literal)
        except ValueError:
            continue
        if value:
            literals.append((source.count("\n", 0, literal.start()) + 1, "literal", value))
    return literals


def format_sites(source):
    sites = []
    for call in re.finditer(rf'format!\(\s*({STRINGS.pattern})', source, re.S):
        try:
            value = rust_text(call)
        except ValueError:
            continue
        parts = re.split(r"(\{\{|\}\}|\{[^{}]*\})", value)
        if any(part not in ("{{", "}}") for part in parts[1::2]) and sum(map(len, parts[::2])) >= 8:
            pattern = "".join(
                re.escape(part[0]) if index % 2 and part in ("{{", "}}")
                else "(.*?)" if index % 2 else re.escape(part)
                for index, part in enumerate(parts)
            )
            sites.append((source.count("\n", 0, call.start()) + 1, re.compile(pattern, re.S)))
    return sites


def rust_cases(corpus, captures, blobs):
    seen = set()
    sites = {}
    templates = {}
    for kind, path, test, site, name, files in captures:
        entry = name.replace("\\", "/")
        origin = {"path": path, "test": test, "call_line": site, "entry_name": name}
        if kind == "cli" and entry in files:
            files = {path: files[path] for path in {entry, *module_dependencies(entry, files)}}
        key = (path, test, entry, tuple(sorted(files.items())))
        if key in seen:
            continue
        seen.add(key)
        if test in EXCLUDED_PROGRAMS or entry not in files:
            corpus.exclude(origin, EXCLUDED_PROGRAMS.get(test, "ModuleSource にエントリが存在しない。"))
            continue
        program = LINE_COMMENT.sub("", files[entry].decode())
        if kind == "lexer" and not (ITEM.match(program) or DECLARATION.search(program)):
            corpus.exclude(origin, "字句・構文テストの式またはトークン断片。")
            continue
        if not entry.endswith(".cyt") and len(files) == 1:
            entry, files = "main.cyt", {"main.cyt": files[entry]}
        if path not in sites:
            source = blobs[path].decode("utf-8")
            sites[path] = literal_sites(source)
            templates[path] = format_sites(source)
        test_definition = re.search(r"(?m)^\s*fn " + re.escape(test.rsplit("::", 1)[-1]) + r"\s*\(",
                                    blobs[path].decode())
        if test_definition:
            origin["test_line"] = blobs[path].decode().count("\n", 0, test_definition.end()) + 1
        origin["sources"] = {}
        template = False
        for file, data in sorted(files.items()):
            text = data.decode("utf-8")
            lines = [{"line": line, "kind": form} for line, form, value in sites[path]
                     if value == text]
            if not lines:
                lines = [{"line": line, "kind": "format!", "match": "expanded_shape"}
                         for line, pattern in templates[path] if pattern.fullmatch(text)]
            origin["sources"][file] = lines
            template |= not lines or any(line["kind"] != "literal" for line in lines)
        group = "rust_modules" if kind in {"loader", "program"} else (
            "rust_cli" if kind == "cli" else "rust_templates" if template else "rust_literals"
        )
        corpus.add(group, origin, entry, files)


def harness_cases(corpus, start, executable, work):
    abi_path = "tests/extern_scalar_references/run_abi.py"
    abi = run_logged([sys.executable, "-B", start / abi_path, executable], work, "abi", cwd=start)
    abi_folder = Path(os.fsdecode(abi.splitlines()[0]))
    for case in ("reference", "value"):
        captured = {}
        for profile in ("hosted", "freestanding"):
            folder = abi_folder / profile
            invocation = json.loads((folder / f"{case}.json").read_bytes())
            source = Path(invocation["command"][-1])
            if source != folder / f"{case}.cyt" or invocation["exit"] != 0:
                raise ValueError(f"unexpected ABI invocation: {invocation}")
            captured[profile] = source.read_bytes()
        if captured["hosted"] != captured["freestanding"]:
            raise ValueError("ABI generator inputs differ by profile")
        name = case + ".cyt"
        corpus.add("harness", {"path": abi_path, "case": case}, name, {name: captured["hosted"]})

    result_path = "tests/result_errdefer/run_integration.py"
    source = load_script(start / result_path)
    data_path = "tests/result_errdefer/rejection-cases.json"
    cases = json.loads((start / data_path).read_bytes())
    destination = work / "rej"
    count = source.rejection_suite(destination, executable, start / data_path)
    if count != len(cases) * 2:
        raise ValueError("incomplete rejection harness run")
    for case in cases:
        folder = destination / case["name"]
        files = {path: (folder / path).read_bytes() for path in case["files"]}
        if files != {path: text.encode() for path, text in case["files"].items()}:
            raise ValueError(f"rejection harness changed input: {case['name']}")
        corpus.add("harness", {"path": result_path, "case": case["name"], "data": data_path},
                   "main.cyt", files)

    matrix = "tests/saturating/run_matrix.py"
    destination = work / "sat"
    run_logged([sys.executable, "-B", start / matrix, "--cytlusc", executable,
                "--output", destination, "--sections", "math", "effects"],
               work, "sat", cwd=start)
    for source in sorted(destination.glob("*.cyt")):
        corpus.add("harness", {"path": matrix, "case": source.stem}, source.name,
                   {source.name: source.read_bytes()})

    controls = "tests/nonescaping_closures/controls.py"
    destination = work / "nc"
    run_logged([sys.executable, "-B", start / controls, "--compiler", executable,
                "--output", destination], work, "nc", cwd=start)
    for source in sorted(destination.glob("*.cyt")):
        corpus.add("harness", {"path": controls, "case": source.stem}, source.name,
                   {source.name: source.read_bytes()})

    postfix = "tests/postfix_propagation/docs.py"
    folder = work / "pp"
    folder.mkdir()
    count = load_script(start / postfix).verify(executable, folder)
    save(work / "pp.json", {"script": postfix, "exit": 0, "observations": count})
    add_generated_docs(corpus, postfix, folder)
    value_if = "tests/value_if_expressions/run.py"
    folder = work / "vi"
    folder.mkdir()
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        raise ValueError("requires both GCC and Clang")
    counts = load_script(start / value_if).check_guide(executable, compilers, folder)
    save(work / "vi.json", {"script": value_if, "exit": 0, "observations": counts})
    add_generated_docs(corpus, value_if, folder)


def add_generated_docs(corpus, script, folder):
    for source in sorted(folder.glob("*/main.cyt")):
        corpus.add("harness", {"path": script, "case": source.parent.name}, source.name,
                   {source.name: source.read_bytes()})


def guide_harness_cases(corpus, start, executable, work):
    guides = {
        "tests/compile_time_functions/run_guide.py": ("ct", ["guide.cyt", "bad.cyt"]),
        "tests/extern_scalar_references/run_guide.py": ("es", ["guide.cyt"]),
    }
    for script, (label, names) in guides.items():
        output = run_logged([sys.executable, "-B", start / script, executable],
                            work, label, cwd=start)
        folder = Path(os.fsdecode(output.splitlines()[0]))
        for name in names:
            corpus.add("harness", {"path": script, "case": name}, name,
                       {name: (folder / name).read_bytes()})
    script = "tests/compile_time_functions/run_guide.py"
    output = run_logged([sys.executable, "-B", start / script, executable,
                         "--negative-control", "branch"], work, "ct-branch",
                        cwd=start, expected_exit=1)
    path = Path(os.fsdecode(output.splitlines()[0])) / "guide.cyt"
    data = path.read_bytes()
    if b"choose(true, 0)" not in data:
        raise ValueError("compile-time guide branch was not mutated")
    corpus.add("harness", {"path": script, "case": "branch"}, path.name, {path.name: data})


def source_mutations(corpus, start, executable, work):
    slices = "tests/mutable_array_slices/runtime.py"
    mutations = load_script(start / slices).MUTATIONS
    for role, fixture in (("baseline", "sensor-fixed"), ("candidate", "sensor-mutable")):
        path = f"tests/mutable_array_slices/{fixture}.cyt"
        source = (start / path).read_text(encoding="utf-8")
        for case, (before, after, _) in mutations.items():
            if source.count(before) != 1:
                raise ValueError(f"expected one mutation site in {path} for {case}")
            name = f"{role}-wrong-{case}.cyt"
            data = source.replace(before, after).replace("\n", os.linesep).encode("utf-8")
            corpus.add("harness", {"path": slices, "case": name, "base": path}, name, {name: data})

    script = "tests/evaluation_order/test_order.ps1"
    base = "tests/evaluation_order/order.cyt"
    original = (start / base).read_bytes().decode("utf-8-sig")
    for case, before, after in (
        ("hanging-trap", "fn order_boom() -> i32 {", "fn order_boom() -> i32 { while true {}"),
        ("wrong-value", "return 20;", "return 21;"),
        ("missing-entry", "order_left", "renamed_left"),
    ):
        if before not in original:
            raise ValueError(f"missing evaluation order mutation: {case}")
        name = case + ".cyt"
        corpus.add("harness", {"path": script, "case": case, "base": base}, name,
                   {name: original.replace(before, after).encode("utf-8")})

    script = "tests/postfix_propagation/task6_1/run.py"
    for control in ("cleanup", "write"):
        run = load_script(start / script)
        folder = work / control
        folder.mkdir()
        args = argparse.Namespace(compiler=executable, negative_control=control)
        try:
            run.verify(args, folder)
        except RuntimeError as error:
            transpile = folder / "mutated-boundaries" / "transpile-hosted.json"
            if not transpile.is_file() or json.loads(transpile.read_bytes())["exit"] != 0:
                raise
            save(folder / "expected-failure.json", {"error": str(error)})
        else:
            raise ValueError(f"postfix {control} control unexpectedly passed")
        path = folder / "mutated.cyt"
        corpus.add("harness", {"path": script, "case": control}, path.name, {path.name: path.read_bytes()})


def generic_probe_cases(corpus, start, blobs):
    script = "tests/probe_unused_generic.py"
    suffix = load_script(start / script).PROBE
    inputs = {path: (start / path).read_bytes() for path in blobs
              if path.startswith("tests/") and path.endswith(".cyt")}
    for path in inputs:
        entry = PurePosixPath(path).name
        files = {PurePosixPath(file).name: inputs[file] for file in module_dependencies(path, inputs)}
        files[entry] = inputs[path] + suffix
        corpus.add("harness", {"path": script, "case": path}, entry, files)


def freeze(start, executable, output, work):
    if git(start, "rev-parse", "HEAD").decode().strip() != START:
        raise ValueError(f"expected the existing start checkout at {START}")
    if git(start, "-c", "core.excludesfile=", "status", "--porcelain", "--untracked-files=no"):
        raise ValueError(f"tracked files changed in the start checkout: {start}")
    output.mkdir(parents=True, exist_ok=False)
    work.mkdir(parents=True, exist_ok=False)
    blobs = tracked(start)
    required = {f"tests/{name}.rs" for name in REQUIRED_RUST}
    extra = {path for path, data in blobs.items() if re.fullmatch(r"tests/[^/]+\.rs", path)
             and re.search(BOUNDARY, data.decode("utf-8"))} - required
    if "tests/readonly_array_slices.rs" not in extra or required - blobs.keys():
        raise ValueError("incomplete Rust source selection")
    corpus = Corpus(output)
    static_cases(corpus, blobs)
    document_cases(corpus, blobs, start, work)
    rust_cases(corpus, rust_capture(start, executable, work, blobs, sorted(required | extra)), blobs)
    harness_cases(corpus, start, executable, work)
    generic_probe_cases(corpus, start, blobs)
    guide_harness_cases(corpus, start, executable, work)
    source_mutations(corpus, start, executable, work)
    corpus.finish({"pattern": BOUNDARY, "required": sorted(required), "added": sorted(extra)})
    print(dict(Counter(case["group"] for case in corpus.entries)),
          f"exclusions={len(corpus.exclusions)}; logs={work}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("start_checkout", type=Path)
    parser.add_argument("start_compiler", type=Path)
    parser.add_argument("--output", type=Path, default=COMPAT)
    parser.add_argument("--work", type=Path, required=True)
    args = parser.parse_args()
    freeze(args.start_checkout.resolve(), args.start_compiler.resolve(strict=True),
           args.output.resolve(), args.work.resolve())
