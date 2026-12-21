"""Execute the language guide in 32 C lanes, with independent numeric oracles."""
import argparse
from pathlib import Path
import re
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import digest, run, save


def check_emission(c):
    if any(name in c for name in ("CAPACITY", "THRESHOLD", "WIDE", "SAFE", "SIGNED")):
        raise ValueError("CTFE declarations leaked into runtime initialization")
    # choose is reached only from constants, so it is not emitted at all.
    if len(re.findall(r"\bcells\s*\(", c)) != 3 or re.search(r"\bchoose\s*\(", c):
        raise ValueError("expected cells prototype, definition and one runtime call, and no choose")
    if not re.search(r"\bcytlus_items\s*\[\s*6\s*\]", c):
        raise ValueError("the buffer must have a numeric fixed dimension of six")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--negative-control", choices=("value", "vla", "startup", "branch", "location"))
    args = parser.parse_args()
    cli = args.compiler.resolve(strict=True)
    document = ROOT / "docs/LANGUAGE_SPEC.md"
    source = document.read_text(encoding="utf-8").split("<!-- ctfe-guide: shared -->", 1)[1]
    source = source.split("```cytlus\n", 1)[1].split("```", 1)[0]
    if args.negative_control == "branch":
        source = source.replace("choose(false, 0)", "choose(true, 0)")
    logs = ROOT / "target/test-logs/compile-time-functions"
    logs.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="guide-", dir=logs))
    print(folder, flush=True)
    inputs = [cli, document, Path(__file__), ROOT / "tests/result_errdefer/run_integration.py"]
    hashes = {str(path): digest(path) for path in inputs}
    save(folder / "inputs.json", hashes)
    (folder / "guide.cyt").write_text(source, encoding="utf-8")
    harness = """#include <stdint.h>
#include <stdlib.h>
int32_t fixed_buffer(void);
int32_t guide_total(int32_t r, int32_t c);
void cytlus_trap_handler(void) { exit(97); }
int main(void) {
    if (fixed_buffer() != 19) return 1;
    if (guide_total(5, 9) != 45) return 2;
    if (guide_total(-7, 1) != -7) return 3;
    return 0;
}
"""
    if args.negative_control == "value":
        harness = harness.replace("!= 45", "!= 46")
    (folder / "harness.c").write_text(harness, encoding="utf-8")
    executions = 0
    for profile in ("hosted", "freestanding"):
        flags = ["--freestanding"] if profile == "freestanding" else []
        result = run([cli, *flags, folder / "guide.cyt"], folder, profile)
        if not result.stdout or result.stderr:
            raise ValueError("expected generated C without diagnostics")
        c = result.stdout.decode("utf-8")
        if args.negative_control == "vla":
            c = re.sub(r"\bcytlus_items\[6\]", "cytlus_items[cells(2, 3)]", c, count=1)
        if args.negative_control == "startup":
            c += "\nstatic int ctfe_startup(void) { return cells(2, 3); }\n"
        check_emission(c)
        generated = folder / (profile + ".c")
        generated.write_text(c, encoding="utf-8")
        save(folder / (profile + "-generated.json"), {"sha256": digest(generated)})
        for name in ("gcc", "clang"):
            cc = shutil.which(name)
            if not cc:
                raise RuntimeError(f"missing {name}")
            for std in ("c99", "c11", "c17", "c23"):
                for opt in ("O0", "O2"):
                    lane = folder / f"{profile}-{name}-{std}-{opt}"
                    lane.mkdir()
                    run([cc, "--version"], lane, "version")
                    common = [cc, f"-std={std}", f"-{opt}", "-Wall", "-Wextra", "-Werror", "-Wvla", "-pedantic-errors"]
                    cflags = ["-ffreestanding", "-fno-builtin"] if flags else []
                    obj = lane / "guide.o"
                    run([*common, *cflags, "-c", generated, "-o", obj], lane, "compile")
                    exe = lane / ("guide.exe" if sys.platform == "win32" else "guide")
                    run([*common, folder / "harness.c", obj, "-o", exe], lane, "link")
                    observed = run([exe], lane, "execute")
                    if observed.stdout or observed.stderr:
                        raise ValueError("the guide must produce no output")
                    executions += 1
        bad = folder / "bad.cyt"
        bad.write_text("// 寸法の誤り\nstruct Buffer { data: [i32; (0)] }\n", encoding="utf-8")
        rejected = run([cli, *flags, bad], folder, profile + "-diagnostic", expected_exit=1)
        message = rejected.stderr.decode("utf-8")
        expected_column = 30 if args.negative_control == "location" else 29
        if rejected.stdout or f":2:{expected_column}\n" not in message or "an array type cannot declare zero elements" not in message:
            raise ValueError(f"wrong diagnostic or position: {message}")
    if executions != 32:
        raise ValueError(f"expected 32 executions, got {executions}")
    if any(digest(path) != hashes[str(path)] for path in inputs):
        raise ValueError("an input changed during verification")
    save(folder / "summary.json", {"passed": True, "executions": executions, "oracles": [19, 45, -7]})
    print("合計: 32 PASS: 32 FAIL: 0 SKIP: 0")


if __name__ == "__main__":
    main()
