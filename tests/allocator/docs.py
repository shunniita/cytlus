"""Run the marked allocator examples in docs/STD.md and docs/LANGUAGE_SPEC.md.

usage: docs.py <compiler> <output directory>

Each program runs twice in one process: a region that was not finished stops the second run, and
finishing stops while any block is still live. Heap blocks are counted instead.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
PROFILES = {"hosted": [], "freestanding": ["--freestanding"]}
# run.py runs one configuration per process.
COMPILERS = [os.environ["CYTLUS_ALLOCATOR_CC"]] if "CYTLUS_ALLOCATOR_CC" in os.environ else [
    "gcc -std=c11", "clang -std=c11"]
EXAMPLES = {
    "docs/STD.md": ["repeat", "heap", "wrapper"],
    "docs/LANGUAGE_SPEC.md": ["block", "lent", "transfer", "leak"],
}
NORMAL = ("repeat", "heap", "wrapper", "block", "transfer")
FREE = re.compile(r"(?:defer |errdefer )?[\w.]+\.free\(\w+\);")
LEAKED = 77
STOPPED = 99
BEFORE = f"""#include <stdint.h>
#include <stdlib.h>
static int live;
static void *count_malloc(size_t size) {{ void *data = malloc(size); live += data != NULL; return data; }}
static void count_free(void *data) {{ live--; free(data); }}
static void stop(void) {{ exit({STOPPED}); }}
#define malloc count_malloc
#define free count_free
#define abort stop
#define main example_main
"""
AFTER = f"""
#undef main
void cytlus_trap_handler(void) {{ stop(); }}
int main(int argc, char **argv) {{
    (void)argv;
    for (int run = 0; run < argc; run++) {{
        int code = example_main();
        if (live != 0) {{ return {LEAKED}; }}
        if (code != 0) {{ return code; }}
    }}
    return 0;
}}
"""


def require(condition, message):
    if not condition:
        raise ValueError(message)


def examples():
    """Map each name to its source and the C or text block attached to it."""
    found = {}
    for document, names in EXAMPLES.items():
        text = (ROOT / document).read_text(encoding="utf-8")
        blocks = re.findall(r"^<!-- allocator-example: ([a-z]+) -->\n```cytlus\n(.*?)^```$"
                            r"(?:\n\n(?!```)[^\n]+)?(?:\n\n```(?:c|text)\n(.*?)^```$)?", text, re.M | re.S)
        require([name for name, _, _ in blocks] == names and text.count("<!-- allocator-example:") == len(names),
                f"{document}: unexpected allocator examples")
        found.update((name, (source, attached)) for name, source, attached in blocks)
    return found


def compile_cytlus(compiler, case, source, profile):
    case.mkdir(parents=True, exist_ok=True)
    (case / "main.cyt").write_text(source, encoding="utf-8")
    (case / "out.h").unlink(missing_ok=True)
    result = subprocess.run([compiler, *PROFILES[profile], "main.cyt", "--emit-header", "out.h"],
                            cwd=case, capture_output=True, timeout=20)
    return result.returncode, result.stdout.decode("utf-8"), result.stderr.decode("utf-8").replace("\r\n", "\n")


def run(compiler, case, source, profile, cc, runs=2, caller=""):
    """Give the exit code after running the program `runs` times in one process."""
    code, c, errors = compile_cytlus(compiler, case, source, profile)
    require(code == 0 and not errors, f"{case}: exit {code}\n{errors}")
    (case / "program.c").write_text(BEFORE + c + caller + AFTER, encoding="utf-8")
    exe = case / "program.exe"
    if cc.startswith("cl "):
        flags = ["/nologo", "/Fe:program.exe"]
    else:
        flags = ["-o", exe, *(["-ffreestanding"] if profile == "freestanding" else [])]
    subprocess.run([*cc.split(), *flags, "program.c"], cwd=case, check=True)
    return subprocess.run([exe, *["again"] * (runs - 1)], cwd=case, timeout=20).returncode


def check_normal(compiler, out, name, block, profile, cc):
    source, attached = block
    caller = attached if name == "repeat" else ""
    label = f"{name}-{profile}-{cc.split()[0]}"
    code = run(compiler, out / label, source, profile, cc, caller=caller)
    require(code == 0, f"{label}: exit {code}, expected 0 without leaks")
    # Removing any one release must be noticed, or the run above proves nothing about leaks.
    for index, match in enumerate(FREE.finditer(source)):
        broken = source[:match.start()] + source[match.end():]
        code = run(compiler, out / f"{label}-unfreed{index}", broken, profile, cc, caller=caller)
        expected = LEAKED if name == "heap" else STOPPED
        require(code == expected, f"{label}: exit {code} without `{match[0]}`, expected {expected}")
    require(FREE.search(source), f"{name}: no release to remove")


def check_leak(compiler, out, source, profile, cc):
    label = f"leak-{profile}-{cc.split()[0]}"
    finished = source.replace("{ return 0; }", "{ alloc.finish(a); return 0; }")
    require(finished.count("alloc.finish(a);") == 1, "leak: cannot insert the finish call")
    cases = [("documented", source, 1, 0), ("again", source, 2, STOPPED), ("finished", finished, 1, STOPPED)]
    if profile == "hosted":
        heap = source.replace("alloc.fixed(8)", "alloc.heap()").replace("alloc.Fixed", "alloc.Heap")
        cases.append(("heap", heap, 1, LEAKED))
    for case, text, runs, expected in cases:
        code = run(compiler, out / f"{label}-{case}", text, profile, cc, runs)
        require(code == expected, f"{label} {case}: exit {code}, expected {expected}")


def check_rejected(compiler, out, name, source, expected, profile, exact=True):
    case = out / f"{name}-{profile}-rejected"
    code, c, errors = compile_cytlus(compiler, case, source, profile)
    # The CLI ends each rendered diagnostic with an extra blank line.
    matches = errors == expected + "\n" if exact else expected in errors
    require(code == 1 and not c and matches and not (case / "out.h").exists(),
            f"{name} {profile}: expected only the documented error, got exit {code}\n{errors}")


def main():
    compiler, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    blocks = examples()
    source, expected = blocks["heap"]
    check_rejected(compiler, out, "heap", source, expected, "freestanding", exact=False)
    for profile in PROFILES:
        check_rejected(compiler, out, "lent", *blocks["lent"], profile)
    with ThreadPoolExecutor(4) as pool:
        jobs = [pool.submit(check_normal, compiler, out, name, blocks[name], profile, cc)
                for name in NORMAL for profile in PROFILES for cc in COMPILERS
                if (name, profile) != ("heap", "freestanding")]
        jobs += [pool.submit(check_leak, compiler, out, blocks["leak"][0], profile, cc)
                 for profile in PROFILES for cc in COMPILERS]
        for job in jobs:
            job.result()
    print(f"PASS allocator: {len(jobs)} runs of {len(NORMAL) + 1} examples, 2 rejected examples, logs={out}")


if __name__ == "__main__":
    main()
