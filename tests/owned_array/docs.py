#!/usr/bin/env python3
"""Extract, compile and execute the owned-array documentation examples.

--extract writes the inputs. The Rust tests turn each input into C, or into the rendered
diagnostics when it is rejected. --generated then checks both against the table below.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import copy
import importlib.util
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location("owned_string_runtime", HERE.parent / "owned_string/runtime.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)

# Hand-written oracle: exit codes, never derived from the documents, the C or its output.
# None marks an example that every profile rejects with the diagnostics shown in the document.
EXAMPLES = {
    "docs/LANGUAGE_SPEC.md": {"shared-slices": 21, "basics": 24, "walking": None, "update": 12, "transfer": 10},
    "docs/STD.md": {"sources": 25, "recover": 78, "regions": 34, "handle": 0, "wipe": 10},
    "docs/RELEASE-v0.4.0.md": {"release-largest": 79},
    "README.md": {"readme": 30},
    "README.ja.md": {"readme-ja": 30},
}
CODES = {name: code for names in EXAMPLES.values() for name, code in names.items()}
HOSTED_ONLY = {"sources": "`array.heap` is not available in freestanding output"}
PROFILES = ("hosted", "freestanding")
# README が示す、確保元をヒープに替えた版。
HEAP = "-on-heap"
MARKER = "<!-- owned-array-example:"
BLOCK = re.compile(r"^<!-- owned-array-example: ([a-z-]+) -->\n```cytlus\n(.*?)^```$"
                   r"(?:\n\n```(c|text)\n(.*?)^```$)?", re.M | re.S)
RELEASE = re.compile(r"(?:defer |errdefer )?array\.(free|finish)\([^)]*\);")
LEAKED, STOPPED, WRONG = 77, 99, 78
BEFORE = f"""#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
static int docs_live;
static void *docs_malloc(size_t size) {{ void *data = malloc(size); docs_live += data != NULL; return data; }}
static void docs_free(void *data) {{ docs_live--; free(data); }}
static void docs_stop(void) {{ exit({STOPPED}); }}
void cytlus_trap_handler(void);
void cytlus_trap_handler(void) {{ docs_stop(); }}
#define malloc(size) docs_malloc(size)
#define free(pointer) docs_free(pointer)
#define abort docs_stop
#define main docs_example_main
int docs_example_main(void);
"""
# Two runs in one process: a region that is still in use, or still holds an array, stops the second.
AFTER = f"""
#undef main
int main(void) {{
    (void)docs_malloc;
    (void)docs_free;
    for (int run = 0; run < 2; run++) {{
        if (docs_example_main() != EXPECTED) {{ return {WRONG}; }}
        if (docs_live != 0) {{ return {LEAKED}; }}
        AFTER_RUN
    }}
    return 0;
}}
"""


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_documents():
    paths = [*sorted((ROOT / "docs").glob("*.md")), *sorted(ROOT.glob("README*.md"))]
    return {path.relative_to(ROOT).as_posix(): path.read_text(encoding="utf-8") for path in paths}


def extract(documents):
    """Every block that imports the module belongs to exactly one marker, in exactly one checker."""
    found = {}
    for document, text in documents.items():
        blocks = list(BLOCK.finditer(text))
        names = [block[1] for block in blocks]
        require(names == list(EXAMPLES.get(document, {})) and text.count(MARKER) == len(names),
                f"{document}: missing, extra, duplicate or malformed example")
        covered = {block.start(2) for block in blocks}
        for source in re.finditer(r"^```(?:cytlus|cyt)\n(.*?)^```$", text, re.M | re.S):
            require(not re.search(r"\bimport\s+array\s*;", source[1]) or source.start(1) in covered,
                    f"{document}: unmarked owned-array example")
        for block in blocks:
            name, source, language, attached = block.groups()
            # string と io の例は、それぞれの検査が数えて実行する。
            require(not re.search(r"\bimport\s+(string|io)\s*;", source), f"{name}: owned by another checker")
            require(not re.search(r"-example[^\n]*-->\n$", text[:block.start()]), f"{name}: marked twice")
            code = CODES[name]
            require(language == {None: "text"}.get(code, "c" if name == "handle" else None),
                    f"{name}: unexpected attached block")
            if code is not None:
                claim = re.compile(r"終了コードは([0-9]+)です|exits with ([0-9]+)\.")
                near = text[max(0, block.start() - 400):block.start()] if document.startswith("README") \
                    else text[block.end():block.end() + 200]
                claims = [int(first or second) for first, second in claim.findall(near)]
                require(claims and claims[-1 if document.startswith("README") else 0] == code,
                        f"{name}: the document claims {claims}, expected {code}")
            found[name] = {"source": source, "attached": attached or ""}
    missing = sorted(set(CODES) - set(found))
    require(not missing, f"missing examples: {missing}")
    return found


def variants(name, source):
    """The example itself, and one copy without each release that must be noticed."""
    rows = [(name, source, 0)]
    if CODES[name] is None:
        return rows
    for index, match in enumerate(RELEASE.finditer(source)):
        heap = "(h)" in match[0]
        if heap and match[1] == "finish":
            continue  # ヒープの使用終了は何もしないので、消しても結果は変わらない。
        rows.append((f"{name}-unreleased{index}", source[:match.start()] + source[match.end():], STOPPED))
    if name == "sources":
        rows.append((f"{name}-leaked", source.replace("    defer array.free(&mut a, xs);\n", "")
                     .replace("std.unwrap_or(std.ok(middle(&mut a, 9, 2, 5)), 0)", "5"), LEAKED))
    if name == "wipe":
        rows.append((f"{name}-unwiped", source.replace("        bytes.fill(&mut key, 0);\n", ""), "residue"))
    if name.startswith("readme"):
        rows.append((f"{name}{HEAP}", source.replace("array.fixed::<i32>(8)", "array.heap::<i32>()"), 0))
    require(len(rows) > 1, f"{name}: no release to remove")
    require(len({text for _, text, _ in rows}) == len(rows), f"{name}: a control changed nothing")
    return rows


def records(examples):
    rows = []
    for name, example in examples.items():
        for stem, source, expected in variants(name, example["source"]):
            for profile in PROFILES[:1] if stem.endswith(HEAP) else PROFILES:
                rejected = CODES[name] is None or (name in HOSTED_ONLY and profile == "freestanding")
                rows.append({"name": name, "stem": stem, "profile": profile, "source": source,
                             "expected": "rejected" if rejected else expected, "attached": example["attached"]})
    return rows


def extract_controls(documents):
    path = "docs/LANGUAGE_SPEC.md"
    text = documents[path]
    first = BLOCK.search(text)
    unmarked = "\n```cytlus\n" + first[2] + "```\n"
    before, heading, owned = text.partition("\n## 所有配列\n")
    changes = {
        "missing-example": text.replace(first[0], "", 1),
        "duplicate-example": text.replace(first[0], first[0] + "\n\n" + first[0], 1),
        "renamed-marker": text.replace(MARKER, "<!-- unmarked:", 1),
        "unmarked-example": text + unmarked,
        "marked-twice": text.replace(first[0], "<!-- owned-string-example: basics -->\n" + first[0], 1),
        "claimed-by-two-checkers": text.replace("import array;\n", "import array;\nimport string;\n", 1),
        "changed-exit-code": text.replace("終了コードは24です", "終了コードは25です", 1),
        "missing-diagnostics": before + heading + owned.replace(
            "```text\nerror: cannot change, mutably borrow or move this place while `x`", "```c\nerror: cannot change", 1),
    }
    controls = []
    for label, changed in changes.items():
        require(changed != text, f"{label}: the control changed nothing")
        controls.append({"control": label, "detected": runner.rejects(lambda: extract({**documents, path: changed}))})
    other = {**documents, "docs/TRAITS.md": documents["docs/TRAITS.md"] + unmarked}
    controls.append({"control": "unmarked-in-another-document", "detected": runner.rejects(lambda: extract(other))})
    for missing_doc in EXAMPLES:
        without = {k: v for k, v in documents.items() if k != missing_doc}
        controls.append({
            "control": f"missing-document:{missing_doc}",
            "detected": runner.rejects(lambda d=without: extract(d)),
        })
    return controls


def prepare(output, documents, examples):
    (output / "sources").mkdir(parents=True)
    rows = records(examples)
    for row in rows:
        (output / "sources" / f"{row['stem']}.cyt").write_text(row["source"], encoding="utf-8", newline="\n")
    entries = "".join(f"{row['profile']}\t{row['stem']}\n" for row in rows)
    (output / "entries.tsv").write_text(entries, encoding="utf-8", newline="\n")
    runner.save_json(output / "manifest.json", rows)
    controls = extract_controls(documents)
    runner.save_json(output / "extraction-controls.json", controls)
    missed = [control["control"] for control in controls if not control["detected"]]
    require(not missed, f"extraction controls were accepted: {missed}")
    return len(rows)


def check_rejected(generated, row):
    stem = f"{row['stem']}-{row['profile']}"
    require(not (generated / f"{stem}.c").exists(), f"{stem}: C was generated")
    rendered = (generated / f"{stem}.err").read_text(encoding="utf-8").replace("\r\n", "\n")
    if CODES[row["name"]] is None:
        require(rendered == row["attached"] + "\n", f"{stem}: undocumented diagnostics\n{rendered}")
    else:
        require(HOSTED_ONLY[row["name"]] in rendered, f"{stem}: unexpected diagnostics\n{rendered}")


def build_and_run(generated, output, configuration, row):
    stem, profile = row["stem"], row["profile"]
    directory = output / re.sub(r"[^a-zA-Z0-9]+", "-", configuration) / profile / stem
    directory.mkdir(parents=True)
    # 上書きした値が領域に残っていないこと、上書きを省くと 1, 2, 3, 4 がそのまま残ることを記憶域から確かめる。
    if row["stem"] == "wipe-unwiped":
        residue = "for (int i = 0; i < 4; i++) { if (cytlus_owned_storage_0[i] != (uint8_t)(i + 1)) { return 80; } } return 79;"
    elif row["name"] == "wipe":
        residue = "for (int i = 0; i < 4; i++) { if (cytlus_owned_storage_0[i] != 0) { return 79; } }"
    else:
        residue = ""
    after = AFTER.replace("EXPECTED", str(CODES[row["name"]])).replace("AFTER_RUN", residue)
    c = (generated / f"{stem}-{profile}.c").read_text(encoding="utf-8")
    source, executable = directory / "program.c", directory / "program.exe"
    source.write_text(BEFORE + c + row["attached"] + after, encoding="utf-8", newline="\n")
    cc = configuration.split()
    if cc[0] == "cl":
        command = [*cc, "/nologo", "/utf-8", "/W3", "/WX", "/wd4101", str(source), f"/Fe{executable}"]
    else:
        warnings = ["-pedantic-errors", "-Wall", "-Wextra", "-Werror"]
        command = [*cc, *warnings, *(["-ffreestanding"] if profile == "freestanding" else []),
                   str(source), "-o", str(executable)]
    build = runner.execute(command, directory / "build", 120)
    require(build["exit"] == 0, f"{directory}: the C build failed\n{bytes.fromhex(build['stderr']).decode()}")
    return {"configuration": configuration, "profile": profile, "stem": stem,
            **runner.execute([str(executable)], directory / "run", 20)}


def validate(rows, configurations, manifest):
    wanted = {(cc, row["profile"], row["stem"]): row["expected"] for cc in configurations
              for row in manifest if row["expected"] != "rejected"}
    observed = [(row["configuration"], row["profile"], row["stem"]) for row in rows]
    require(len(observed) == len(wanted) and set(observed) == set(wanted), "missing, extra or duplicate execution")
    for row, key in zip(rows, observed, strict=True):
        code = {"residue": 79}.get(wanted[key], wanted[key])
        require(runner.matches(row, {"exit": code, "stdout": "", "stderr": ""}), f"unexpected execution: {key}")


def result_controls(rows, configurations, manifest):
    changes = {"missing-result": rows[1:], "duplicate-result": rows + rows[:1]}
    normal = next(i for i, row in enumerate(rows) if row["stem"] == "basics")
    mutant = next(i for i, row in enumerate(rows) if "-unreleased" in row["stem"])
    for label, index, fields in (("wrong-exit", normal, {"exit": WRONG}), ("output", normal, {"stdout": "00"}),
                                 ("undetected-leak", mutant, {"exit": 0}), ("mutant-crash", mutant, {"exit": 2}),
                                 ("timeout", mutant, {"timed_out": True, "exit": None})):
        changes[label] = copy.deepcopy(rows)
        changes[label][index].update(fields)
    return [{"control": label, "detected": runner.rejects(lambda: validate(changed, configurations, manifest))}
            for label, changed in changes.items()]


def execute_all(args, output, examples, summary):
    manifest = json.loads((args.generated / "manifest.json").read_text(encoding="utf-8"))
    require(manifest == records(examples), "generated inputs differ from the current documents")
    configurations = runner.compiler_configurations(args.cc)
    for row in manifest:
        if row["expected"] == "rejected":
            check_rejected(args.generated, row)
    accepted = [row for row in manifest if row["expected"] != "rejected"]
    with ThreadPoolExecutor(args.jobs) as pool:
        jobs = [pool.submit(build_and_run, args.generated.resolve(), output, cc, row)
                for cc in configurations for row in accepted]
        rows = [job.result() for job in jobs]
    runner.save_json(output / "observations.json", rows)
    validate(rows, configurations, manifest)
    controls = result_controls(rows, configurations, manifest)
    require(all(control["detected"] for control in controls), "a result control was accepted")
    summary.update(configurations=configurations, executions=len(rows), rejections=len(manifest) - len(accepted))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--extract", action="store_true")
    parser.add_argument("--generated", type=Path)
    parser.add_argument("--output", required=True, type=Path, help="new output directory")
    parser.add_argument("--cc", action="append")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    summary = {"passed": False, "examples": 0}
    try:
        documents = read_documents()
        examples = extract(documents)
        summary["examples"] = len(examples)
        if args.extract:
            summary["inputs"] = prepare(output, documents, examples)
        else:
            require(args.generated, "--extract or --generated is required")
            execute_all(args, output, examples, summary)
        summary["passed"] = True
    except (ValueError, OSError) as error:
        summary["error"] = str(error)
    runner.save_json(output / "summary.json", summary)
    print(json.dumps(summary, indent=2, ensure_ascii=False))
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
