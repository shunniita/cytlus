#!/usr/bin/env python3
"""Extract and execute the seven pre-publication owned-string documentation examples.

The Rust test uses the private Task 2.2 loader to generate C. --generated reuses
that C for additional compiler configurations; --cc may be repeated for a matrix.
"""

import argparse
import copy
import json
from pathlib import Path
import re
import sys

from runtime import compiler_configurations, execute, matches, rejects, save_json

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = {
    "docs/LANGUAGE_SPEC.md": ["lifecycle", "zero", "cleanup", "recovery"],
    "docs/STD.md": ["bytes"],
    "README.md": ["readme"],
    "README.ja.md": ["readme-ja"],
}
BLOCK = re.compile(r"^<!-- owned-string-example: ([a-z-]+) -->\n```cytlus\n(.*?)^```\n\n"
                   r"<!-- owned-string-result: \1 -->\n```json\n(.*?)^```$", re.M | re.S)
FREE = re.compile(r"(?:defer |errdefer )?string\.free\(&mut a, s\);")
STOPPED = {"exit": 98, "stderr": "owned-string-docs-stop"}
PREAMBLE = r"""#include <stdio.h>
#include <stdlib.h>
static void docs_stop(void) { fputs("owned-string-docs-stop", stderr); fflush(stderr); exit(98); }
#define abort docs_stop
#define main docs_example_main
"""
AFTER = r"""
#undef main
void cytlus_trap_handler(void) { docs_stop(); }
int main(void) {
    for (int run = 0; run < 2; ++run) {
        int code = docs_example_main();
        if (code != 0) { return code; }
    }
    return 0;
}
"""


def expected(name):
    # Independent, hand-written oracle: never derive it from emitted C or output.
    return {"profiles": ["hosted"] if name == "bytes" else ["hosted", "freestanding"],
            "exit": 0, "stdout": "A\0é\né" if name == "bytes" else "", "stderr": ""}


def extract(documents):
    found = {}
    for document, names in EXAMPLES.items():
        text = documents[document]
        blocks = list(BLOCK.finditer(text))
        if ([block[1] for block in blocks] != names
                or text.count("<!-- owned-string-example:") != len(names)
                or text.count("<!-- owned-string-result:") != len(names)):
            raise ValueError(f"{document}: missing, extra, duplicate or malformed example")
        covered = {block.start(2) for block in blocks}
        for source in re.finditer(r"^```cytlus\n(.*?)^```$", text, re.M | re.S):
            if re.search(r"\bimport\s+string\s*;", source[1]) and source.start(1) not in covered:
                raise ValueError(f"{document}: unmarked owned-string example")
        for block in blocks:
            name, source, result = block.groups()
            if name in found or json.loads(result) != expected(name):
                raise ValueError(f"{document}: duplicate name or changed expected result: {name}")
            if not FREE.search(source) or "alloc.finish(a);" not in source:
                raise ValueError(f"{name}: no verifiable cleanup")
            found[name] = source
    return found


def records(examples):
    rows = []
    for name, source in examples.items():
        variants = [(name, source, False)]
        variants += [(f"{name}-unfreed{i}", source[:match.start()] + source[match.end():], True)
                     for i, match in enumerate(FREE.finditer(source))]
        for stem, text, mutant in variants:
            for profile in expected(name)["profiles"]:
                rows.append({"name": name, "stem": stem, "source": text,
                             "profile": profile, "mutant": mutant})
    return rows


def extract_controls(documents):
    controls = []
    path = "docs/LANGUAGE_SPEC.md"
    first = BLOCK.search(documents[path])
    for label, replacement in (("missing-example", ""), ("duplicate-example", first[0] * 2),
                               ("unmarked-example", first[0].replace("owned-string-example:", "unmarked:"))):
        altered = dict(documents)
        altered[path] = documents[path][:first.start()] + replacement + documents[path][first.end():]
        controls.append({"control": label, "detected": rejects(lambda: extract(altered))})
    altered = dict(documents)
    altered[path] += "\n```cytlus\n" + first[2] + "```\n"
    controls.append({"control": "extra-unmarked-example", "detected": rejects(lambda: extract(altered))})
    for field, value in (("exit", 4), ("stdout", "wrong"), ("stderr", "wrong"),
                         ("profiles", ["hosted"])):
        altered = dict(documents)
        result = expected("lifecycle")
        result[field] = value
        replacement = first[0].replace(first[3], json.dumps(result) + "\n")
        altered[path] = documents[path][:first.start()] + replacement + documents[path][first.end():]
        controls.append({"control": f"document-result-{field}", "detected": rejects(lambda: extract(altered))})
    return controls


def prepare(output, documents, examples):
    (output / "sources").mkdir(parents=True)
    rows = records(examples)
    for row in rows:
        (output / "sources" / f"{row['stem']}.cyt").write_text(row["source"], encoding="utf-8", newline="\n")
    (output / "entries.tsv").write_text("".join(f"{r['profile']}\t{r['stem']}\n" for r in rows),
                                       encoding="utf-8", newline="\n")
    save_json(output / "manifest.json", rows)
    controls = extract_controls(documents)
    save_json(output / "extraction-controls.json", controls)
    if not all(control["detected"] for control in controls):
        raise ValueError("an extraction negative control was accepted")
    return len(rows)


def validate(rows, configurations, manifest):
    keys = {(cc, item["profile"], item["stem"]) for cc in configurations for item in manifest}
    observed = [(row["configuration"], row["profile"], row["stem"]) for row in rows]
    if len(observed) != len(keys) or set(observed) != keys:
        raise ValueError("missing, extra or duplicate execution")
    by_key = {(item["profile"], item["stem"]): item for item in manifest}
    for row in rows:
        item = by_key[row["profile"], row["stem"]]
        if item["mutant"]:
            # A bare nonzero exit, timeout or crash is not evidence of detected leakage.
            # The first alloc.finish stops before the second execution. In the
            # hosted bytes example, both writes precede the missing cleanup.
            wanted = {**STOPPED, "stdout": expected(item["name"])["stdout"]}
        else:
            wanted = expected(item["name"])
            wanted["stdout"] *= 2  # Both executions in the same process must succeed.
        if not matches(row, wanted):
            raise ValueError(f"unexpected execution: {row['configuration']}/{row['profile']}/{row['stem']}")


def result_controls(rows, configurations, manifest):
    controls = []
    for name, changed in (("missing-result", rows[1:]), ("duplicate-result", rows + rows[:1])):
        controls.append({"control": name, "detected": rejects(lambda: validate(changed, configurations, manifest))})
    normal = next(i for i, item in enumerate(rows) if "-unfreed" not in item["stem"])
    for field, value in (("exit", 4), ("stdout", b"wrong".hex()), ("stderr", b"wrong".hex())):
        changed = copy.deepcopy(rows)
        changed[normal][field] = value
        controls.append({"control": f"observed-{field}",
                         "detected": rejects(lambda: validate(changed, configurations, manifest))})
    mutant = next(i for i, item in enumerate(rows) if "-unfreed" in item["stem"])
    for name, fields in (("arbitrary-mutant-failure", {"exit": 2}),
                         ("missing-stop-marker", {"stderr": ""}),
                         ("mutant-stdout", {"stdout": b"wrong".hex()}),
                         ("mutant-timeout", {"timed_out": True, "exit": None})):
        changed = copy.deepcopy(rows)
        changed[mutant].update(fields)
        controls.append({"control": name, "detected": rejects(lambda: validate(changed, configurations, manifest))})
    return controls


def compile_command(configuration, source, executable, profile):
    cc = configuration.split()
    if cc[0] == "cl":
        return [*cc, "/nologo", "/utf-8", "/W3", "/WX", "/wd4101", "/D_CRT_SECURE_NO_WARNINGS",
                str(source), f"/Fe{executable}"]
    flags = ["-pedantic-errors", "-Wall", "-Wextra", "-Werror"]
    if profile == "freestanding":
        flags.append("-ffreestanding")
    return [*cc, *flags, str(source), "-o", str(executable)]


def run_matrix(generated, output, configurations, manifest):
    rows, builds = [], []
    for number, cc in enumerate(configurations):
        for item in manifest:
            directory = output / str(number) / item["profile"] / item["stem"]
            directory.mkdir(parents=True)
            source = directory / "program.c"
            c = (generated / f"{item['stem']}-{item['profile']}.c").read_text(encoding="utf-8")
            source.write_text(PREAMBLE + c + AFTER, encoding="utf-8", newline="\n")
            executable = directory / "program.exe"
            build = execute(compile_command(cc, source, executable, item["profile"]), directory / "build", 120)
            builds.append({"configuration": cc, "profile": item["profile"], "stem": item["stem"], **build})
            if build["exit"] != 0 or build["error"] or build["timed_out"]:
                continue
            row = execute([str(executable)], directory / "run", 20)
            rows.append({"configuration": cc, "profile": item["profile"], "stem": item["stem"], **row})
    save_json(output / "builds.json", builds)
    save_json(output / "observations.json", rows)
    validate(rows, configurations, manifest)
    controls = result_controls(rows, configurations, manifest)
    save_json(output / "result-controls.json", controls)
    if not all(control["detected"] for control in controls):
        raise ValueError("a result negative control was accepted")
    return rows, controls


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--extract", action="store_true")
    parser.add_argument("--generated", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--cc", action="append")
    args = parser.parse_args()
    output = args.output.resolve()
    summary = {"passed": False, "examples": 7, "executions": 0}
    try:
        documents = {path: (ROOT / path).read_text(encoding="utf-8") for path in EXAMPLES}
        examples = extract(documents)
        if args.extract:
            summary["inputs"] = prepare(output, documents, examples)
        else:
            if args.generated is None:
                raise ValueError("--extract or --generated is required")
            output.mkdir(parents=True)
            manifest = json.loads((args.generated / "manifest.json").read_text(encoding="utf-8"))
            if manifest != records(examples):
                raise ValueError("generated inputs differ from current documentation")
            rows, controls = run_matrix(args.generated.resolve(), output, compiler_configurations(args.cc), manifest)
            summary["executions"] = len(rows)
            summary["negative_controls"] = len(controls)
        summary["passed"] = True
    except (ValueError, OSError) as error:
        summary["error"] = str(error)
    output.mkdir(parents=True, exist_ok=True)
    save_json(output / "summary.json", summary)
    print(json.dumps(summary, indent=2))
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
