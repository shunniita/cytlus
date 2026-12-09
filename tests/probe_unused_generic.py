"""Compare CLI outcomes after appending an unused generic to each fixture."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


PROBE = b"\nfn __gf_probe<T>(x: T) -> T { return x; }\n"


def compile_file(compiler, root):
    return subprocess.run([compiler, str(root)], capture_output=True, timeout=20)


def main():
    repo = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description=__doc__)
    name = "cytlusc.exe" if os.name == "nt" else "cytlusc"
    parser.add_argument(
        "compiler", type=Path, nargs="?", default=repo / "target" / "debug" / name
    )
    compiler = parser.parse_args().compiler.resolve(strict=True)
    tests = repo / "tests"
    fixtures = sorted(path.relative_to(tests) for path in tests.rglob("*.cyt"))
    if not fixtures:
        raise SystemExit("no Cytlus fixtures found")

    counts = {0: 0, 1: 0}
    failures = 0
    with tempfile.TemporaryDirectory(prefix="cytlus-generic-probe-") as temp:
        copy = Path(temp) / "tests"
        for fixture in fixtures:
            dest = copy / fixture
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(tests / fixture, dest)
        for fixture in fixtures:
            root = copy / fixture
            source = root.read_bytes()
            before = compile_file(compiler, root)
            root.write_bytes(source + PROBE)
            after = compile_file(compiler, root)
            root.write_bytes(source)
            if before.returncode in counts:
                counts[before.returncode] += 1
            if before.returncode not in counts or after.returncode != before.returncode:
                failures += 1
                print(f"{fixture}: exit {before.returncode} -> {after.returncode}")
                print((after.stderr or before.stderr).decode("utf-8", errors="replace").strip())

    print(f"{len(fixtures)} roots ({counts[0]} accepted, {counts[1]} rejected), {failures} failures")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
