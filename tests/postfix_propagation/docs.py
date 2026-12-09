"""Check the published postfix examples through the CLI and strict C builds."""

import argparse
from datetime import datetime, timezone
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
GUIDE = ROOT / "docs/LANGUAGE_SPEC.md"
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import check_rejection, digest, run, save

REJECTIONS = {
    "mismatch": (2, 40, "postfix `?` cannot propagate error type `u8` into `i32`"),
    "cleanup": (2, 14, "postfix `?` is not allowed inside `defer`"),
}


def extract_examples(document, carrier, names):
    section = document.split(f"## 後置`?`による{carrier}の早期返却\n", 1)[1].split("\n## ", 1)[0]
    found = re.findall(r"<!-- postfix-example: ([a-z]+) -->\s*```cytlus\n(.*?)^```$",
                       section, re.S | re.M)
    blocks = dict(found)
    if (len(found) != len(names) or set(blocks) != names
            or section.count("<!-- postfix-example:") != len(names)
            or len(re.findall(r"^```cytlus$", section, re.M)) != len(names)):
        raise ValueError("postfix documentation example inventory changed")
    return blocks


def check_success(folder, compiler, compilers, source, expected, *, standard="c11"):
    count = 0
    harness = folder / "harness.c"
    harness.write_text("#include <stdint.h>\n#include <stdlib.h>\n"
                       "void cytlus_trap_handler(void) { abort(); }\nint32_t cytlus_document_main(void);\n"
                       "int main(void) { return (int)cytlus_document_main(); }\n", encoding="utf-8")
    for profile in ("hosted", "freestanding"):
        flags = ["--freestanding"] if profile == "freestanding" else []
        result = run([compiler, *flags, source], folder, profile + "-transpile")
        if not result.stdout or result.stderr:
            raise ValueError("accepted example must emit C without diagnostics")
        generated = folder / (profile + ".c")
        generated.write_bytes(result.stdout)
        for name, cc in compilers.items():
            label = profile + "-" + name
            common = [cc, "-std=" + standard, "-O2", "-Wall", "-Wextra", "-Werror", "-pedantic-errors",
                      "-include", ROOT / "tests/e2e/c23_reserved_name_probe.h"]
            obj = folder / (label + ".o")
            flags = ["-ffreestanding", "-fno-builtin"] if profile == "freestanding" else []
            run([*common, *flags, "-Dmain=cytlus_document_main", "-c", generated, "-o", obj],
                folder, label + "-compile")
            exe = folder / (label + (".exe" if sys.platform == "win32" else ""))
            run([*common, obj, harness, "-o", exe], folder, label + "-link")
            result = run([exe], folder, label + "-run", expected_exit=expected)
            if result.stdout or result.stderr:
                raise ValueError("runtime must have empty stdout and stderr")
            count += 1
    return count


def verify(compiler, folder):
    compiler = compiler.resolve(strict=True)
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        raise RuntimeError("both GCC and Clang are required")
    paths = [GUIDE, ROOT / "docs/GENERIC_TYPES.md", Path(__file__), compiler,
             ROOT / "tests/result_errdefer/run_integration.py",
             ROOT / "tests/e2e/c23_reserved_name_probe.h"]
    hashes = {str(path): digest(path) for path in paths}
    save(folder / "inputs.json", {"sha256": hashes, "compiler": str(compiler),
         "python": sys.version, "head": run(["git", "rev-parse", "HEAD"], folder, "head").stdout.decode().strip()})
    for name, cc in compilers.items():
        run([cc, "--version"], folder, name + "-version")
    guide = GUIDE.read_text(encoding="utf-8")
    blocks = extract_examples(guide, "Result", {"available", *REJECTIONS})
    option = extract_examples(guide, "Option", {"inventory"})["inventory"]
    count = 0
    for raw, expected in ((3, 0), (0, 1), (-1, 2)):
        directory = folder / ("available-" + str(raw))
        directory.mkdir()
        source = directory / "main.cyt"
        if blocks["available"].count("in_stock(3)") != 1:
            raise ValueError("success example input site is not unique")
        source.write_text(blocks["available"].replace("in_stock(3)", f"in_stock({raw})"), encoding="utf-8")
        count += check_success(directory, compiler, compilers, source, expected)
    if option.count("::Some(3)") != 1:
        raise ValueError("inventory example input site is not unique")
    for constructor, expected in (("Some(3)", 0), ("Some(0)", 1), ("None()", 2)):
        directory = folder / f"inventory-{expected}"
        directory.mkdir()
        source = directory / "main.cyt"
        source.write_text(option.replace("::Some(3)", "::" + constructor), encoding="utf-8")
        count += check_success(directory, compiler, compilers, source, expected)
    for name, (line, column, message) in REJECTIONS.items():
        directory = folder / name
        directory.mkdir()
        source = directory / "main.cyt"
        source.write_text(blocks[name], encoding="utf-8")
        lines = blocks[name].splitlines()
        if blocks[name].count("?") != 1 or lines[line - 1][column - 1] != "?":
            raise ValueError(name + ": documented diagnostic location changed")
        case = {"name": name, "message": message, "needle": "?", "span": 1}
        for profile in ("hosted", "freestanding"):
            flags = ["--freestanding"] if profile == "freestanding" else []
            result = run([compiler, *flags, source], directory, profile, expected_exit=1)
            check_rejection(result, case, source)
            count += 1
    if any(digest(Path(path)) != value for path, value in hashes.items()):
        raise RuntimeError("inputs changed during documentation verification")
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    args = parser.parse_args()
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    folder = ROOT / "target/test-logs/postfix-propagation/docs" / stamp
    folder.mkdir(parents=True)
    try:
        count = verify(args.compiler, folder)
    except (OSError, ValueError, IndexError, RuntimeError, subprocess.TimeoutExpired) as error:
        save(folder / "summary.json", {"passed": False, "error": str(error)})
        print(f"FAIL: {error}; logs={folder}")
        return 1
    save(folder / "summary.json", {"passed": True, "observations": count})
    print(f"PASS: {count} documentation observations; logs={folder}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
