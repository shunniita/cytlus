"""Execute the C and Cytlus code extracted from the integer-reference guide."""
import argparse
from pathlib import Path
import re
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import digest, run, save


def check_lane(cc, generated, folder, flags, expected):
    common = [cc, "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-pedantic-errors"]
    provider = folder / "guide.o"
    program = folder / "guide.generated.o"
    run([*common, "-c", folder.parent / "guide.c", "-o", provider], folder, "provider")
    run([*common, *flags, "-include", folder.parent / "guide.h", "-c", generated,
         "-o", program], folder, "program")
    exe = folder / ("guide.exe" if sys.platform == "win32" else "guide")
    run([cc, program, provider, "-o", exe], folder, "link")
    result = run([exe], folder, "execute", expected_exit=expected)
    if result.stdout or result.stderr:
        raise ValueError("the guide must produce no output")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--negative-control", action="store_true")
    args = parser.parse_args()
    cli = args.compiler.resolve(strict=True)
    document = ROOT / "docs/LANGUAGE_SPEC.md"
    section = document.read_text(encoding="utf-8").split("#### 整数を参照で渡す\n", 1)[1]
    section = section.split("#### C実装とリンクする\n", 1)[0]
    blocks = re.findall(r"```(c|cytlus)\n(.*?)```", section, re.S)
    if [language for language, _ in blocks] != ["c", "c", "cytlus"]:
        raise ValueError("expected the header, provider and Cytlus caller")
    logs = ROOT / "target/test-logs/extern-scalar-references"
    logs.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="guide-", dir=logs))
    print(folder, flush=True)
    inputs = [cli, document, Path(__file__), ROOT / "tests/result_errdefer/run_integration.py"]
    hashes = {str(path): digest(path) for path in inputs}
    save(folder / "inputs.json", hashes)
    for name, (_, code) in zip(("guide.h", "guide.c", "guide.cyt"), blocks):
        (folder / name).write_text(code, encoding="utf-8")
    for profile in ("hosted", "freestanding"):
        flags = ["--freestanding"] if profile == "freestanding" else []
        result = run([cli, *flags, folder / "guide.cyt"], folder, profile)
        if not result.stdout or result.stderr:
            raise ValueError("expected generated C without diagnostics")
        generated = folder / (profile + ".c")
        generated.write_bytes(result.stdout)
        cflags = ["-ffreestanding", "-fno-builtin"] if flags else []
        for name in ("gcc", "clang"):
            cc = shutil.which(name)
            if not cc:
                raise RuntimeError(f"missing {name}")
            lane = folder / (profile + "-" + name)
            lane.mkdir()
            run([cc, "--version"], lane, "version")
            check_lane(cc, generated, lane, cflags, 13 if args.negative_control else 12)
    if any(digest(path) != hashes[str(path)] for path in inputs):
        raise ValueError("an input changed during verification")
    save(folder / "summary.json", {"passed": True, "executions": 4, "expected_exit": 12})
    print("PASS guide: 4 executions with exit 12, independent header and separate C objects")


if __name__ == "__main__":
    main()
