"""Compile and run the C and Cytlus files from the struct-reference guide."""

import argparse
from pathlib import Path
import re
import sys

from run_abi import FREE, PROFILES, ROOT, STRICT, find_tools, generate, run, save, start_run

EXPECTED_FILES = [("guide.h", "c"), ("guide.c", "c"), ("guide.cyt", "cytlus")]
EXPECTED_EXIT = 12


def extract_examples(document):
    sections = re.findall(r"^#### 構造体を参照で渡す\n(.*?)(?=^#{1,4} |\Z)",
                          document, re.MULTILINE | re.DOTALL)
    if len(sections) != 1:
        raise ValueError("expected exactly one struct-reference guide section")
    blocks = re.findall(r"^`([^`\n]+)`\n\n```(c|cytlus)\n(.*?)^```$",
                        sections[0], re.MULTILINE | re.DOTALL)
    if [(name, language) for name, language, _ in blocks] != EXPECTED_FILES:
        raise ValueError("expected exactly one guide.h, guide.c and guide.cyt block in order")
    return {name: source for name, _, source in blocks}


def check_lane(cc, generated, folder, flags):
    common = [cc, "-std=c11", *STRICT]
    provider = folder / "guide.o"
    program = folder / "guide.generated.o"
    run([*common, "-c", folder.parent / "guide.c", "-o", provider], folder, "provider")
    run([*common, *flags, "-c", generated, "-o", program], folder, "program")
    exe = folder / ("guide.exe" if sys.platform == "win32" else "guide")
    run([cc, program, provider, "-o", exe], folder, "link")
    result = run([exe], folder, "execute", expected_exit=EXPECTED_EXIT)
    if result.stdout or result.stderr:
        raise ValueError("the guide must produce no output")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    cli = parser.parse_args().compiler.resolve(strict=True)
    document = ROOT / "docs/LANGUAGE_SPEC.md"
    folder = start_run("guide", cli, [document, Path(__file__).resolve()])
    for name, source in extract_examples(document.read_text(encoding="utf-8")).items():
        (folder / name).write_text(source, encoding="utf-8")

    compilers = find_tools(with_symbols=False)
    for name, cc in compilers.items():
        if not cc:
            raise RuntimeError(f"missing {name}")
        run([cc, "--version"], folder, f"{name}-version")

    executions = 0
    for profile in PROFILES:
        generated = generate(cli, folder / "guide.cyt", folder, profile, profile)
        flags = FREE if profile == "freestanding" else ()
        for name, cc in compilers.items():
            lane = folder / f"{profile}-{name}"
            lane.mkdir()
            check_lane(cc, generated, lane, flags)
            executions += 1

    save(folder / "summary.json", {"passed": True, "executions": executions,
                                   "expected_exit": EXPECTED_EXIT})
    print(f"PASS guide: {executions} executions with exit {EXPECTED_EXIT}, separate C objects")


if __name__ == "__main__":
    main()
