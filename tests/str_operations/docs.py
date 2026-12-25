"""Run the marked borrowed-string examples in the language specification."""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]


def examples():
    spec = (ROOT / "docs/LANGUAGE_SPEC.md").read_text(encoding="utf-8")
    pairs = re.findall(r"^<!-- str-example: ([a-z-]+) -->\n```(cytlus|text|c)\n(.*?)^```$",
                       spec, re.M | re.S)
    keys = [(name, lang) for name, lang, _ in pairs]
    if keys != [("borrow", "cytlus"), ("direct", "cytlus"), ("return", "cytlus"), ("return", "text"),
                ("bytes", "cytlus"), ("bytes", "c")] or spec.count("<!-- str-example:") != len(keys):
        raise ValueError(f"unexpected string examples: {keys}")
    return {(name, lang): body for name, lang, body in pairs}


def main():
    compiler = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]).resolve()
    blocks = examples()
    for name in ("borrow", "direct", "return", "bytes"):
        case = out / name
        case.mkdir(parents=True)
        (case / "main.cyt").write_text(blocks[name, "cytlus"], encoding="utf-8")
        proc = subprocess.run([compiler, "main.cyt"], cwd=case, capture_output=True, timeout=20)
        (case / "diagnostics").write_bytes(proc.stderr)
        (case / "program.c").write_bytes(proc.stdout)
        if name == "return":
            actual = proc.stderr.decode("utf-8").replace("\r\n", "\n")
            # The CLI ends each rendered diagnostic with an extra blank line.
            if proc.returncode != 1 or proc.stdout or actual != blocks[name, "text"] + "\n":
                raise ValueError(f"expected only the documented error, got {proc!r}")
            continue
        if proc.returncode or proc.stderr or not proc.stdout:
            raise ValueError(f"{name}: {proc!r}")
        sources = ["program.c"]
        if name == "bytes":
            (case / "inspect.c").write_text(blocks[name, "c"], encoding="utf-8")
            sources.append("inspect.c")
        for cc in ("gcc", "clang"):
            exe = case / (cc + ".exe")
            subprocess.run([cc, "-std=c11", *sources, "-o", exe], cwd=case, check=True)
            subprocess.run([exe], cwd=case, check=True, timeout=10)
    print(f"PASS borrowed strings: 3 examples x 2 compilers, 1 exact diagnostic, logs={out}")


if __name__ == "__main__":
    main()
