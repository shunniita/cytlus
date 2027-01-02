#!/usr/bin/env python3
"""Extract, build and run the documented struct arrays shared with C, and find outdated statements.

python3 tests/repr_c_slices/docs.py --compiler COMPILER --output NEW_DIRECTORY
"""
import argparse
import importlib.util
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("export_buffers_docs", HERE.parent / "export_buffers/docs.py")
exports = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exports)
runner, require, plain = exports.runner, exports.require, exports.plain

DOCUMENT = exports.DOCUMENT
RELEASE = "docs/RELEASE-v0.6.0.md"
SECTION = "#### 構造体の配列をCと受け渡す\n"
EXAMPLES = {"source": "cytlus", "declarations": "c", "caller": "c", "output": "text"}
RELEASE_EXAMPLES = {"release": "cytlus", "release-declaration": "c"}
RELEASE_EXIT = 22
BLOCK = re.compile(r"^<!-- repr-c-slices-example: ([a-z-]+) -->\n```([a-z]+)\n(.*?)^```$", re.M | re.S)
# Statements that were true while slices at the C boundary held only integers, compared without spaces and markup.
OUTDATED = (
    "外部C関数へ渡せるスライスの要素型は、8つの固定幅整数型とc_charです",
    "スライスの要素は、8つの固定幅整数型とc_charです",
    "fixed-widthintegersorc_char",
)


def extract(documents):
    for path, text in documents.items():
        for statement in OUTDATED:
            require(statement not in plain(text), f"{path}: outdated statement: {statement}")
        require(path in (DOCUMENT, RELEASE) or "repr-c-slices-example:" not in text, f"{path}: unexpected example")
    text = documents[DOCUMENT]
    section = re.split(r"\n#{2,4} ", text.split(SECTION, 1)[1], maxsplit=1)[0]
    blocks = BLOCK.findall(section)
    require([(name, language) for name, language, _ in blocks] == list(EXAMPLES.items()), "the examples differ")
    require(text.count("<!-- repr-c-slices-example:") == len(blocks), "an example is outside the section")
    require(len(re.findall(r"^```[a-z]+$", section, re.M)) == len(blocks), "unmarked example in the section")
    notes = documents[RELEASE]
    released = BLOCK.findall(notes)
    require([(name, language) for name, language, _ in released] == list(RELEASE_EXAMPLES.items()), "the release examples differ")
    require(len(re.findall(r"^```[a-z]+$", notes, re.M)) == len(released), "unmarked example in the release notes")
    require(f"終了コードは{RELEASE_EXIT}です" in notes, "the release notes state another exit code")
    return {name: body for name, _, body in blocks + released}


def as_documented(run, examples):
    shown = bytes.fromhex(run["stdout"]).replace(b"\r\n", b"\n").decode()
    return run["exit"] == 0 and not run["timed_out"] and not run["error"] and shown == examples["output"]


def declares_exactly(header, declarations):
    """Whether the whole header after its includes is documented, so that no structure can be left out."""
    return re.fullmatch(r"#ifndef .*\n#define .*\n(?:#include <.*>\n)+\n(.*)#endif\n", header, re.S)[1] == declarations


def check_headers(output, examples, profile):
    for directory, name in ((profile, "declarations"), (f"release-{profile}", "release-declaration")):
        header = (output / directory / "cytlus_exports.h").read_text("utf-8")
        documented = examples[name]
        require(declares_exactly(header, documented), f"{directory}: the documented header differs\n{header}")
        for changed in ("", documented[documented.index("} NodeState;\n\n") + len("} NodeState;\n\n"):], documented + "\n"):
            require(not declares_exactly(header, changed), f"{directory}: control was accepted: {changed!r}")


def controls(documents, examples):
    text = documents[DOCUMENT]
    first = BLOCK.search(text)[0]
    for name, changed in {
        "missing": text.replace(first, "", 1),
        "duplicate": text.replace(first, first + "\n\n" + first, 1),
        "unmarked": text.replace("<!-- repr-c-slices-example: output -->\n", "", 1),
        "outside": text + "\n" + first,
        "outdated": text + "\nスライスの要素は、8つの固定幅整数型と`c_char`です。",
    }.items():
        require(changed != text, f"{name}: the control changed nothing")
        require(runner.rejects(lambda: extract({**documents, DOCUMENT: changed})), f"control was accepted: {name}")
    good = {"exit": 0, "timed_out": False, "error": "", "stdout": examples["output"].encode().hex()}
    require(as_documented(good, examples), "the documented output was rejected")
    for changed in ({"exit": 1}, {"timed_out": True}, {"stdout": (examples["output"] + "x").encode().hex()}):
        require(not as_documented({**good, **changed}, examples), f"control was accepted: {changed}")


def check(compiler, output, examples, profile):
    directory = output / profile
    exports.generate(compiler, directory, examples["source"], examples["declarations"], profile)
    source = directory / "caller.c"
    handler = exports.HANDLER if profile == "freestanding" else ""
    source.write_text(examples["caller"] + handler, "utf-8", newline="\n")
    configurations = runner.compiler_configurations(None)
    for number, configuration in enumerate(configurations):
        executable = directory / f"caller{number}.exe"
        command = runner.compiler_command(configuration, profile, directory / "generated.c", source, executable)
        build = runner.execute(command, directory / f"build{number}", 120)
        require(build["exit"] == 0, f"{profile}: C build failed\n{bytes.fromhex(build['stderr']).decode()}")
        run = runner.execute([str(executable)], directory / f"run{number}", 20)
        require(as_documented(run, examples), f"{profile}: {run}")
    return len(configurations)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="new output directory")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    documents = {**exports.read_documents(), RELEASE: (exports.ROOT / RELEASE).read_text(encoding="utf-8")}
    examples = extract(documents)
    controls(documents, examples)
    runs = sum(check(args.compiler.resolve(), output, examples, profile) for profile in runner.PROFILES)
    runs += sum(exports.check_release(args.compiler.resolve(), output, examples, profile, RELEASE_EXIT) for profile in runner.PROFILES)
    for profile in runner.PROFILES:
        check_headers(output, examples, profile)
    print(f"PASS struct-slice documentation: {len(examples)} blocks, {runs} executions")


if __name__ == "__main__":
    sys.exit(main())
