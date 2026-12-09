"""Check repr(C) reference prototypes in the same C translation unit."""

import argparse
from itertools import product
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SUPPORT = ROOT / "tests/result_errdefer"
sys.path.insert(0, str(SUPPORT))
from run_integration import digest, run, save

PROFILES = ("hosted", "freestanding")
TOOLS = {"gcc": "nm", "clang": "llvm-nm"}
STANDARDS = ("c99", "c11", "c17", "c23")
OPTIMIZATIONS = ("O0", "O2")
STRICT = ("-pedantic-errors", "-Wall", "-Wextra", "-Werror")
FREE = ("-ffreestanding", "-fno-builtin")
CONTROL_PARAMETERS = {
    "missing-const": ("const struct Point *", "struct Point *"),
    "extra-const": ("struct Segment *", "const struct Segment *"),
    "different-tag": ("const struct Point *", "const struct Other *"),
    "by-value": ("const struct Point *", "struct Point"),
}


def start_run(label, cli, inputs):
    logs = ROOT / "target/test-logs/erc"
    logs.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix=label + "-", dir=logs))
    print(root, flush=True)
    run(["git", "rev-parse", "HEAD"], root, "revision")
    run(["git", "status", "--porcelain", "--untracked-files=all"], root, "status")
    save(root / "inputs.json", {
        str(path): digest(path)
        for path in [cli, Path(__file__).resolve(), SUPPORT / "run_integration.py", *inputs]
    })
    return root


def generate(cli, source, folder, profile, name):
    flags = ["--freestanding"] if profile == "freestanding" else []
    result = run([cli, *flags, source], folder, "gen-" + name)
    if not result.stdout or result.stderr:
        raise ValueError(f"{name}: expected generated C without diagnostics")
    generated = folder / (name + ".c")
    generated.write_bytes(result.stdout)
    return generated


def find_tools(with_symbols):
    paths = {name: shutil.which(name) for name in TOOLS}
    if with_symbols:
        for compiler, symbol_tool in TOOLS.items():
            if executable := paths[compiler]:
                # Prefer the compiler's own toolchain when both installs provide nm.
                paths[symbol_tool] = (shutil.which(symbol_tool, path=str(Path(executable).parent))
                                      or shutil.which(symbol_tool))
    return paths


def run_matrix(root, profiles, check, *, with_symbols=False):
    probe = root / "probe.c"
    probe.write_text("int probe(void) { return 0; }\n", encoding="utf-8")
    tool_paths = find_tools(with_symbols)
    for name, path in tool_paths.items():
        if path:
            run([path, "--version"], root, name + "-version")

    passed, missing, failed = [], {}, {}
    for profile, compiler, standard, opt in product(profiles, TOOLS, STANDARDS, OPTIMIZATIONS):
        label = f"{profile[0]}-{compiler}-{standard}-{opt}"
        folder = root / label
        folder.mkdir()
        executable = tool_paths[compiler]
        nm = tool_paths.get(TOOLS[compiler])
        if not executable or (with_symbols and not nm):
            missing[label] = f"missing {compiler if not executable else TOOLS[compiler]}"
            continue
        cc = (executable, f"-std={standard}", f"-{opt}", *STRICT)
        flags = FREE if profile == "freestanding" else ()
        try:
            run([*cc, *flags, "-c", probe, "-o", folder / "probe.o"], folder, "probe")
        except (OSError, RuntimeError, subprocess.TimeoutExpired) as exc:
            missing[label] = str(exc)
            continue
        try:
            check(cc, flags, profile, nm, folder)
        except (OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as exc:
            failed[label] = str(exc)
        else:
            passed.append(label)

    total = len(profiles) * len(TOOLS) * len(STANDARDS) * len(OPTIMIZATIONS)
    save(root / "summary.json", {
        "expected": total, "passed": passed, "missing": missing, "failed": failed,
    })
    print(f"Configurations: {len(passed)}/{total} passed")
    print("Missing configurations: " + (", ".join(missing) or "none"))
    for label, reason in failed.items():
        print(f"FAIL {label}: {reason}", file=sys.stderr)
    return len(passed), int(len(passed) != total)


def check_prototypes(cc, generated, headers, folder):
    obj = folder / "abi.o"
    for name, header in headers.items():
        positive = name == "positive"
        result = run([*cc, "-include", header, "-c", generated, "-o", obj],
                     folder, name, expected_exit=0 if positive else 1)
        if positive and result.stderr:
            raise ValueError(f"positive prototype produced diagnostics: {result.stderr!r}")
        if not positive and not re.search(rb"\berror: conflicting types for [^\r\n]*\binspect\b",
                                          result.stderr):
            raise ValueError(f"{name}: expected conflicting types for inspect: {result.stderr!r}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    cli = parser.parse_args().compiler.resolve(strict=True)
    source, shapes, forward = (HERE / name for name in ("abi.cyt", "shapes.cyt", "forward.h"))
    root = start_run("abi", cli, [source, shapes, forward])
    generated = generate(cli, source, root, "hosted", "abi")

    headers = {"positive": forward}
    original = forward.read_text(encoding="utf-8")
    for name, (parameter, changed) in CONTROL_PARAMETERS.items():
        if original.count(parameter) != 1:
            raise ValueError(f"{name}: expected exactly one parameter to replace")
        header = original.replace(parameter, changed)
        if name == "different-tag":
            header = "struct Other;\n" + header
        headers[name] = root / (name + ".h")
        headers[name].write_text(header, encoding="utf-8")

    def check(cc, _flags, _profile, _nm, folder):
        check_prototypes(cc, generated, headers, folder)

    passed, status = run_matrix(root, ("hosted",), check)
    print(f"Completed configurations: {passed} x {len(headers)} prototype checks "
          f"({passed} positive, {passed * len(CONTROL_PARAMETERS)} rejected)")
    return status


if __name__ == "__main__":
    sys.exit(main())
