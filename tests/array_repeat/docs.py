#!/usr/bin/env python3
"""Extract, compile and execute the repeat-literal documentation examples.

python3 tests/array_repeat/docs.py --compiler COMPILER --output NEW_DIRECTORY
"""
import argparse
import importlib.util
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location("owned_string_runtime", HERE.parent / "owned_string/runtime.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)

DOCUMENT = "docs/LANGUAGE_SPEC.md"
# Hand-written oracle: exit codes. None marks an example rejected with the diagnostics shown in the document.
EXAMPLES = {"table": 6, "buffer": 14, "grid": 28, "once": 12, "mismatch": None, "uncopyable": None}
SECTIONS = ("### 同じ値の配列を作る\n",)
BLOCK = re.compile(r"^<!-- array-repeat-example: ([a-z]+) -->\n```cytlus\n(.*?)^```$(?:\n\n```text\n(.*?)^```$)?", re.M | re.S)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_documents():
    paths = [*sorted((ROOT / "docs").glob("*.md")), *sorted(ROOT.glob("README*.md"))]
    return {path.relative_to(ROOT).as_posix(): path.read_text(encoding="utf-8") for path in paths}


def extract(documents):
    found = {}
    for path, text in documents.items():
        blocks = list(BLOCK.finditer(text))
        require(text.count("<!-- array-repeat-example:") == len(blocks), f"{path}: malformed example")
        require(path == DOCUMENT or not blocks, f"{path}: unexpected example")
        for block in blocks:
            name, source, diagnostics = block.groups()
            require(name in EXAMPLES and name not in found, f"unknown or duplicate example: {name}")
            code = EXAMPLES[name]
            require((code is None) == (diagnostics is not None), f"{name}: unexpected attached block")
            require(code is None or f"終了コードは{code}です" in text[block.end():block.end() + 100],
                    f"{name}: the document does not state exit code {code}")
            found[name] = (source, diagnostics)
    require(set(found) == set(EXAMPLES), f"missing examples: {sorted(set(EXAMPLES) - set(found))}")
    for title in SECTIONS:
        section = documents[DOCUMENT].split(title, 1)[1].split("\n### ", 1)[0]
        require(section.count("```cytlus\n") == len(re.findall(r"^<!-- array-repeat-example: ", section, re.M)),
                f"unmarked example in {title.strip()}")
    return found


def controls(documents):
    text = documents[DOCUMENT]
    first = BLOCK.search(text)[0]
    changes = {
        "missing": text.replace(first, "", 1),
        "duplicate": text.replace(first, first + "\n\n" + first, 1),
        "unmarked": text.replace("<!-- array-repeat-example: grid -->\n", "", 1),
        "exit-code": text.replace("終了コードは28です", "終了コードは29です", 1),
        "diagnostics": text.replace("```text\nerror: expected 2 elements", "```c\nerror: expected 2 elements", 1),
    }
    for name, changed in changes.items():
        require(changed != text, f"{name}: the control changed nothing")
        require(runner.rejects(lambda: extract({**documents, DOCUMENT: changed})), f"control was accepted: {name}")


def check(compiler, output, name, source, diagnostics, profile):
    directory = output / profile / name
    directory.mkdir(parents=True)
    (directory / "main.cyt").write_text(source, encoding="utf-8", newline="\n")
    # The shown diagnostics name main.cyt, so run beside it.
    flags = ["--freestanding"] if profile == "freestanding" else []
    result = runner.subprocess.run([str(compiler), *flags, "main.cyt"], cwd=directory, capture_output=True, timeout=60)
    if EXAMPLES[name] is None:
        rendered = result.stderr.decode("utf-8").replace("\r\n", "\n")
        require(result.returncode == 1 and not result.stdout and rendered == diagnostics + "\n",
                f"{name} {profile}: undocumented diagnostics\n{rendered}")
        return 0
    require(result.returncode == 0, f"{name} {profile}: {result.stderr.decode('utf-8')}")
    generated = directory / "program.c"
    generated.write_bytes(result.stdout + b"\nvoid cytlus_trap_handler(void);\nvoid cytlus_trap_handler(void) { for (;;) {} }\n")
    configurations = runner.compiler_configurations(None)
    for number, configuration in enumerate(configurations):
        executable = directory / f"program{number}.exe"
        freestanding = ["-ffreestanding"] if profile == "freestanding" else []
        command = [*configuration.split(), *freestanding, "-pedantic-errors", "-Wall", "-Wextra", "-Werror", str(generated), "-o", str(executable)]
        build = runner.execute(command, directory / f"build{number}", 120)
        require(build["exit"] == 0, f"{name} {profile}: C build failed\n{bytes.fromhex(build['stderr']).decode()}")
        run = runner.execute([str(executable)], directory / f"run{number}", 20)
        require(runner.matches(run, {"exit": EXAMPLES[name], "stdout": "", "stderr": ""}), f"{name} {profile}: {run}")
    return len(configurations)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="new output directory")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    documents = read_documents()
    examples = extract(documents)
    controls(documents)
    runs = sum(check(args.compiler.resolve(), output, name, *example, profile)
               for name, example in examples.items() for profile in runner.PROFILES)
    print(f"PASS repeat-literal documentation: {len(examples)} examples, {runs} executions")


if __name__ == "__main__":
    sys.exit(main())
