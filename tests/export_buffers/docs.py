#!/usr/bin/env python3
"""Extract, build and run the documented C callers of exported functions, and find outdated statements.

python3 tests/export_buffers/docs.py --compiler COMPILER --output NEW_DIRECTORY
"""
import argparse
import importlib.util
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location("export_buffers_runtime", HERE / "runtime.py")
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)
runner = runtime.runner

DOCUMENT = "docs/LANGUAGE_SPEC.md"
RELEASE = "docs/RELEASE-v0.5.0.md"
SECTION = "#### Cからバッファと参照を受け取る\n"
EXAMPLES = {"summary": "cytlus", "declarations": "c", "caller": "c", "output": "text", "stop": "c"}
RELEASE_EXAMPLES = {"release": "cytlus", "release-declaration": "c"}
RELEASE_EXIT = 49
BLOCK = re.compile(r"^<!-- export-buffers-example: ([a-z-]+) -->\n```([a-z]+)\n(.*?)^```$", re.M | re.S)
# Statements that were true before exports could receive slices and references, compared without spaces and markup.
OUTDATED = (
    "exportの仮引数の参照は拒否",
    "外部C宣言の仮引数にだけ書けます",
    "exportの参照引数",
    "exportの仮引数や戻り値には参照を使えません",
    "exportのスライス引数",
    "export・constfn・無名関数の署名には可変スライス引数",
    "exportの引数と戻り値に不透明型",
    "usingoneasanexportparameter",
)
HANDLER = "\n#include <stdlib.h>\nvoid cytlus_trap_handler(void);\nvoid cytlus_trap_handler(void) { fflush(stdout); _Exit(99); }\n"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def plain(text):
    return re.sub(r"[\s`#\[\]]", "", text)


def read_documents():
    # Older release notes describe the version they were written for.
    paths = [path for path in sorted((ROOT / "docs").glob("*.md")) if not path.name.startswith("RELEASE-")]
    paths += [ROOT / RELEASE]
    paths += [*sorted(ROOT.glob("README*.md")), ROOT / ".kiro/steering/tech.md"]
    return {path.relative_to(ROOT).as_posix(): path.read_text(encoding="utf-8") for path in paths}


def extract(documents):
    found = {}
    for path, text in documents.items():
        for statement in OUTDATED:
            require(statement not in plain(text), f"{path}: outdated statement: {statement}")
        blocks = BLOCK.findall(text)
        require(text.count("<!-- export-buffers-example:") == len(blocks), f"{path}: malformed example")
        known = {DOCUMENT: EXAMPLES, RELEASE: RELEASE_EXAMPLES}.get(path, {})
        for name, language, body in blocks:
            require(known.get(name) == language and name not in found, f"{path}: unknown or duplicate example: {name}")
            found[name] = body
    expected = {**EXAMPLES, **RELEASE_EXAMPLES}
    require(set(found) == set(expected), f"missing examples: {sorted(set(expected) - set(found))}")
    require(f"終了コードは{RELEASE_EXIT}です" in documents[RELEASE], "the release notes state another exit code")
    section = re.split(r"\n#{2,4} ", documents[DOCUMENT].split(SECTION, 1)[1], maxsplit=1)[0]
    require(len(re.findall(r"^```[a-z]+$", section, re.M)) == len(EXAMPLES), "unmarked example in the section")
    return found


def as_documented(name, profile, run, examples):
    """Whether a run printed what the document shows and ended the way it describes."""
    shown = bytes.fromhex(run["stdout"]).replace(b"\r\n", b"\n").decode()
    if run["timed_out"] or run["error"]:
        return False
    if name == "caller":
        return run["exit"] == 0 and shown == examples["output"]
    stopped = run["exit"] == 99 if profile == "freestanding" else run["exit"] != 0
    return stopped and shown == "before\n"


def controls(documents, examples):
    text = documents[DOCUMENT]
    first = BLOCK.search(text)[0]
    changes = {
        "missing": text.replace(first, "", 1),
        "duplicate": text.replace(first, first + "\n\n" + first, 1),
        "unmarked": text.replace("<!-- export-buffers-example: stop -->\n", "", 1),
        "outdated": text + "\n`#[export]` の参照引数は未提供",
        "outdated-plain": text + "\nexportの参照引数は未提供",
    }
    for name, changed in changes.items():
        require(changed != text, f"{name}: the control changed nothing")
        require(runner.rejects(lambda: extract({**documents, DOCUMENT: changed})), f"control was accepted: {name}")
    row = {"timed_out": False, "error": "", "stderr": ""}
    for profile in runner.PROFILES:
        stop = {**row, "exit": 99, "stdout": b"before\n".hex()}
        printed = {**row, "exit": 0, "stdout": examples["output"].encode().hex()}
        require(as_documented("caller", profile, printed, examples), "the documented output was rejected")
        require(as_documented("stop", profile, stop, examples), "the documented stop was rejected")
        for name, changed in (
            ("caller", {**printed, "stdout": (examples["output"] + "x").encode().hex()}),
            ("caller", {**printed, "exit": 1}),
            ("stop", {**stop, "exit": 0}),
            ("stop", {**stop, "stdout": b"before\nafter\n".hex()}),
            ("stop", {**stop, "exit": None, "timed_out": True}),
        ):
            require(not as_documented(name, profile, changed, examples), f"control was accepted: {name} {changed}")


def generate(compiler, directory, source, declarations, profile):
    directory.mkdir(parents=True)
    (directory / "main.cyt").write_text(source, encoding="utf-8", newline="\n")
    flags = ["--freestanding"] if profile == "freestanding" else []
    command = [str(compiler), *flags, str(directory / "main.cyt"), "--emit-header", str(directory / "cytlus_exports.h")]
    result = runner.execute(command, directory / "compile", 60)
    require(result["exit"] == 0, f"{profile}: {bytes.fromhex(result['stderr']).decode()}")
    (directory / "generated.c").write_bytes(bytes.fromhex(result["stdout"]))
    header = (directory / "cytlus_exports.h").read_text("utf-8")
    require(f"\n{declarations}#endif" in header, f"{profile}: undocumented declarations\n{header}")


def check_release(compiler, output, examples, profile, expected=RELEASE_EXIT):
    directory = output / f"release-{profile}"
    generate(compiler, directory, examples["release"], examples["release-declaration"], profile)
    handler = directory / "handler.c"
    handler.write_text("#include <stdio.h>" + HANDLER, "utf-8", newline="\n")
    configurations = runner.compiler_configurations(None)
    for number, configuration in enumerate(configurations):
        executable = directory / f"release{number}.exe"
        command = runner.compiler_command(configuration, profile, directory / "generated.c", handler, executable)
        build = runner.execute(command, directory / f"build{number}", 120)
        require(build["exit"] == 0, f"release {profile}: C build failed\n{bytes.fromhex(build['stderr']).decode()}")
        run = runner.execute([str(executable)], directory / f"run{number}", 20)
        require(runner.matches(run, {"exit": expected, "stdout": "", "stderr": ""}), f"release {profile}: {run}")
    return len(configurations)


def check(compiler, output, examples, profile):
    directory = output / profile
    generate(compiler, directory, examples["summary"], examples["declarations"], profile)
    configurations = runner.compiler_configurations(None)
    for number, configuration in enumerate(configurations):
        for name in ("caller", "stop"):
            source = directory / f"{name}.c"
            source.write_text(examples[name] + (HANDLER if profile == "freestanding" else ""), "utf-8", newline="\n")
            executable = directory / f"{name}{number}.exe"
            command = runner.compiler_command(configuration, profile, directory / "generated.c", source, executable)
            build = runner.execute(command, directory / f"build-{name}{number}", 120)
            require(build["exit"] == 0, f"{name} {profile}: C build failed\n{bytes.fromhex(build['stderr']).decode()}")
            run = runner.execute([str(executable)], directory / f"run-{name}{number}", 20)
            require(as_documented(name, profile, run, examples), f"{name} {profile}: {run}")
    return 2 * len(configurations)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="new output directory")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    documents = read_documents()
    examples = extract(documents)
    controls(documents, examples)
    runs = sum(run(args.compiler.resolve(), output, examples, profile)
               for run in (check, check_release) for profile in runner.PROFILES)
    print(f"PASS export-buffers documentation: {len(examples)} blocks, {runs} executions")


if __name__ == "__main__":
    sys.exit(main())
