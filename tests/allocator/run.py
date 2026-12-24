"""Run the allocator tests that execute C in every available compiler configuration.

usage: run.py <output directory> [--jobs N]

Writes a log per configuration, summary.json and summary.md. Exits with 1 when a test fails, a
control or a mutation goes unnoticed, or GCC or Clang is missing. Other missing tools are listed as
unavailable and never counted as passed.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from itertools import product
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
UNITS = [ROOT / "target/allocator-codegen", ROOT / "target/allocator-programs"]
WINDOWS = os.name == "nt"
# This test sets up AddressSanitizer by itself, under file names that parallel runs would share.
OWN_SANITIZER = "elements_read_before_a_free_are_clean_under_address_sanitizer"
# Sanitizers add calls to their runtime to every object.
SYMBOLS = "a_fixed_region_alone_needs_no_heap_or_library"
MODULES = ["programs::", "owners::", "profiles::", "bytes::", "lifetime::"]

GOOD = "int main(void) { return 0; }\n"
CONTROLS = {
    "address": ("heap-use-after-free", """#include <stdlib.h>
int main(void) {
    volatile char *p = malloc(1);
    if (p == 0) { return 0; }
    free((void *)p);
    return p[0] * 0;
}
"""),
    "undefined": ("signed integer overflow", """#include <limits.h>
int main(int argc, char **argv) {
    volatile int n = INT_MAX;
    (void)argv;
    n = n + argc;
    return 0;
}
"""),
}

TRAP = r"\{ cytlus_trap\(\); \}"
OWNER = "cytlus_alloc_owner->cytlus_alloc_"
ZERO = r"cytlus_alloc_zero\((?!uint8_t)[^;]*;"
GROWN = (r"(\+= cytlus_alloc_size - cytlus_alloc_old_length;)(.*?)"
         r"(if \(cytlus_alloc_old_length == 0\) \{)(.*?)(" + ZERO + ")")
# name, saved unit, pattern, replacement, number of matches. Every match gives a mutant of its own.
MUTATIONS = [
    ("signed index check", "bytes-bounds-Freestanding",
     r"if \(index < 0 \|\| \(uint64_t\)index >= length\) " + TRAP, "", 1),
    ("unsigned index check", "bytes-bounds-Freestanding", r"if \(index >= length\) " + TRAP, "", 1),
    ("range check", "bytes-bounds-Freestanding",
     r"\(cytlus_temp\d+ > cytlus_temp\d+ \|\| cytlus_temp\d+ > cytlus_temp\d+\) \? cytlus_trap\(\)",
     "0 ? cytlus_trap()", 48),
    ("owner check, fixed", "fixed-operations-Hosted",
     r"cytlus_alloc_block->cytlus_alloc_block_owner != cytlus_alloc_owner \|\|", "", 1),
    ("owner check, heap and fixed", "stop-Hosted",
     r"cytlus_alloc_block->cytlus_alloc_block_owner != cytlus_alloc_owner \|\|", "", 1),
    ("active check of a block", "prologue-Hosted",
     rf"\(cytlus_alloc_owner != 0 && !{OWNER}active\)", "false", 1),
    ("active check of init", "fixed-operations-Hosted", rf"if \({OWNER}active\) " + TRAP, "", 1),
    ("active check of finish", "fixed-operations-Hosted", rf"!{OWNER}active \|\| ", "", 1),
    ("live check of finish", "fixed-operations-Hosted", rf" \|\| {OWNER}live != 0", "", 1),
    ("live limit", "fixed-operations-Hosted", rf"if \({OWNER}live == UINTMAX_MAX\) " + TRAP, "", 1),
    ("negative length", "fixed-operations-Hosted", r"if \(cytlus_alloc_requested < 0\) " + TRAP, "", 1),
    ("capacity check", "fixed-operations-Hosted",
     r"if \(cytlus_alloc_size [^{]*(?:top|available)\) \{ return false; \}", "", 3),
    ("zeroing, fixed", "fixed-operations-Hosted", ZERO, "", 2),
    ("zeroing, heap", "heap-recorded-Hosted", ZERO, "", 2),
    ("zeroing of a block grown from empty", "profile-Freestanding", ZERO.replace("[^;]*", "[^;]*old_length[^;]*"),
     r"if (cytlus_alloc_old_length > 0) { \g<0> }", 1),
    ("zeroing of a moved block", "profile-Freestanding", "(?s)" + GROWN, r"\1 \5 \2 \3 \5 \4", 1),
    ("size_t rejection", "heap-narrow-Hosted", r"if \(cytlus_alloc_size > SIZE_MAX\) \{ return false; \}", "", 2),
]


def slug(text):
    return "-".join(re.findall(r"[0-9A-Za-z]+", text))


def units(name):
    return [file for directory in UNITS for file in directory.glob(f"*-{name}.*") if file.is_file()]


def execute(command, env=None, cwd=ROOT, timeout=1200):
    """Return the exit code, or None when the program cannot start or finish, and its output."""
    try:
        result = subprocess.run(command, env=env, cwd=cwd, capture_output=True, timeout=timeout)
    except (OSError, subprocess.TimeoutExpired) as error:
        return None, str(error)
    return result.returncode, (result.stdout + result.stderr).decode("utf-8", "replace")


def found(program, env):
    path = next(value for key, value in env.items() if key.upper() == "PATH")
    return shutil.which(program, path=path)


def first_line(text):
    return next((line.strip() for line in text.splitlines() if line.strip()), "")


class Matrix:
    def __init__(self, output, jobs):
        self.output, self.jobs = output, jobs
        self.rows, self.controls, self.mutations, self.versions = [], [], [], {}
        self.tests, self.compiler = self.build()

    def build(self):
        command = ["cargo", "test", "--locked", "--offline", "--no-run", "--lib", "--test", "allocator",
                   "--message-format=json"]
        result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True)
        artifacts = [json.loads(line) for line in result.stdout.splitlines() if line.startswith(b"{")]
        binaries = {artifact["target"]["kind"][0]: artifact["executable"]
                    for artifact in artifacts if artifact.get("executable")}
        library = next(kind for kind in binaries if kind not in ("test", "bin"))
        tests = [("library", binaries[library], ["codegen::allocator::"]), ("programs", binaries["test"], MODULES)]
        return tests, binaries["bin"]

    def program(self, name, configuration, env, text):
        """Build and run one C file; None as the exit code means that it could not be built."""
        source = self.output / "probes" / f"{name}-{slug(configuration)}.c"
        source.parent.mkdir(exist_ok=True)
        source.write_text(text, encoding="utf-8")
        exe = source.with_suffix(".exe")
        words = configuration.split()
        flags = ["/nologo", f"/Fe{exe}", f"/Fo{source.with_suffix('.obj')}"] if words[0] == "cl" else ["-o", exe]
        if found(words[0], env) is None:
            return None, f"{words[0]} not found"
        words[0] = found(words[0], env)
        code, printed = execute([*words, *flags, source], env, source.parent)
        return execute([exe], env, source.parent, 60) if code == 0 else (None, printed)

    def configurations(self):
        """Yield the kind, the configuration and its environment, or the reason why there is none."""
        env = dict(os.environ)
        for compiler, std, level in product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("-O0", "-O2")):
            configuration = f"{compiler} -std={std} {level}"
            if std == "c23" and self.program("probe", configuration, env, GOOD)[0] is None:
                configuration = f"{compiler} -std=c2x {level}"
            yield "standard", configuration, env
        msvc, reason = None, "MSVC runs only on Windows"
        if WINDOWS:
            msvc, reason = runpy.run_path(str(ROOT / "tests/io_print/run.py"))["load_msvc_env"]()
        for std, level in product(("c11", "c17"), ("/Od", "/O2")):
            yield "msvc", f"cl /std:{std} {level}", msvc or reason
        for sanitizer, compiler in product(CONTROLS, ("gcc", "clang")):
            for level in ("-O0", "-O2"):
                extra = "-fno-omit-frame-pointer" if sanitizer == "address" else "-fno-sanitize-recover=all"
                yield sanitizer, f"{compiler} -std=c99 {level} -fsanitize={sanitizer} {extra}", env
        yield "address", "cl /std:c11 /Od /fsanitize=address", msvc or reason

    def sanitizer_env(self, kind, configuration, env):
        """Reports go to files, because a stopping test cannot tell them from the stop it expects."""
        reports = self.output / "reports" / slug(configuration)
        reports.mkdir(parents=True)
        env = dict(env)
        options = f"symbolize=0:log_path='{(reports / 'report').as_posix()}'"
        # A stop test abandons its blocks on purpose, and huge requests must fail as they do without the sanitizer.
        env["ASAN_OPTIONS"] = f"detect_leaks=0:allocator_may_return_null=1:{options}"
        env["UBSAN_OPTIONS"] = options
        # The Clang that comes with the default MSYS2 environment has no sanitizer runtime.
        other = Path("C:/msys64/clang64/bin")
        if WINDOWS and configuration.startswith("clang") and other.is_dir():
            key = next(key for key in env if key.upper() == "PATH")
            env[key] = f"{other}{os.pathsep}{env[key]}"
        return env, reports

    def prepare(self, kind, configuration, env):
        """Add a row to the summary and tell whether the configuration can run."""
        row = {"kind": kind, "configuration": configuration, "status": "unavailable", "detail": ""}
        self.rows.append(row)
        if isinstance(env, str):
            row["detail"] = env
            return None
        reports = None
        if kind in CONTROLS:
            env, reports = self.sanitizer_env(kind, configuration, env)
        code, printed = self.program("probe", configuration, env, GOOD)
        if code != 0:
            errors = [line for line in printed.splitlines() if re.search(r"cannot find|\berror( \w+)?:", line)]
            row["detail"] = errors[0] if errors else first_line(printed)
            if kind == "standard":
                row["status"] = "failed"
            return None
        compiler = configuration.split()[0]
        path = found(compiler, env)
        printed = execute([path] if compiler == "cl" else [path, "--version"], env)[1]
        self.versions[path] = next(line for line in printed.splitlines() if re.search(r"\d+\.\d+\.\d+", line))
        if reports:
            expected, text = CONTROLS[kind]
            code, _ = self.program("control", configuration, env, text)
            logged = "".join(file.read_text(errors="replace") for file in reports.iterdir())
            detected = code not in (0, None) and expected in logged
            self.controls.append({"configuration": configuration, "expected": expected, "detected": detected})
            for file in reports.iterdir():
                file.unlink()
        return row, env, reports

    def run(self, row, env, reports):
        name = slug(row["configuration"])
        env = {**env, "CYTLUS_ALLOCATOR_CC": row["configuration"]}
        for file in units(name):
            file.unlink()
        skipped = [OWN_SANITIZER] + ([SYMBOLS] if reports else [])
        failures, log = [], ""
        row["passed"] = 0
        for label, binary, filters in self.tests:
            skip = [word for test in skipped for word in ("--skip", test)]
            code, printed = execute([binary, *filters, *skip, "--test-threads=1"], env)
            log += printed
            summary = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed", printed)
            row["passed"] += int(summary[1]) if summary else 0
            if code != 0:
                failures += re.findall(r"^test (\S+) .*FAILED$", printed, re.M) or [f"{label}: exit {code}"]
        documents = ROOT / "target/allocator-docs" / name
        code, printed = execute([sys.executable, ROOT / "tests/allocator/docs.py", self.compiler, documents], env)
        log += printed
        row["documents"] = code == 0
        if code != 0:
            failures.append("docs.py")
        built = [file.name for file in units(name) if file.suffix in (".exe", ".o")]
        row["hosted"] = sum("-Hosted-" in unit for unit in built)
        row["freestanding"] = sum("-Freestanding-" in unit for unit in built)
        row["narrow"] = any(unit.startswith("heap-narrow-") for unit in built)
        # A refused huge request leaves only a warning.
        failures += [f"sanitizer report {file.name}" for file in (reports.iterdir() if reports else [])
                     if re.search("ERROR: |runtime error: ", file.read_text(errors="replace"))]
        row["status"] = "failed" if failures else "passed"
        row["detail"] = ", ".join(failures)
        (self.output / f"{name}.log").write_text(log, encoding="utf-8")
        print(row["status"], row["configuration"], row["detail"], flush=True)

    def check_counts(self):
        """A test that stops building its C must not look like a pass."""
        for sanitized in (False, True):
            rows = [row for row in self.rows if row["status"] == "passed" and (row["kind"] in CONTROLS) == sanitized]
            counts = [tuple(row[key] for key in ("passed", "hosted", "freestanding", "narrow")) for row in rows]
            for row, count in zip(rows, counts):
                if count != max(counts) or not all(count):
                    row.update(status="failed", detail=f"counts differ from {max(counts)}")

    def mutate(self, pool):
        def outcome(name, text):
            return self.program(f"mutant-{slug(name)}", "gcc -std=c99 -O0 -w -DHEAP=1", dict(os.environ), text)

        controls = {}
        for name, unit, pattern, replacement, expected in MUTATIONS:
            row = {"mutation": name, "unit": unit, "mutants": expected, "detected": 0, "problem": ""}
            self.mutations.append(row)
            file = next((file for file in units("gcc-std-c99-O0") if file.name == f"{unit}-gcc-std-c99-O0.c"), None)
            if file is None:
                row["problem"] = "the unit is missing"
                continue
            text = file.read_text(encoding="utf-8")
            if unit not in controls:
                controls[unit] = outcome(f"none-{unit}", text)
            matches = list(re.finditer(pattern, text))
            if len(matches) != expected or controls[unit][0] != 0:
                row["problem"] = f"{len(matches)} matches, unmutated exit {controls[unit][0]}"
                continue
            mutants = [text[:match.start()] + match.expand(replacement) + text[match.end():] for match in matches]
            results = list(pool.map(outcome, [f"{name}-{index}" for index in range(expected)], mutants))
            for code, printed in results:
                if code is None:
                    row["problem"] = first_line(printed)
                elif (code, printed) != controls[unit]:
                    row["detected"] += 1
            row["evidence"] = first_line(results[0][1]) if results[0][0] == 1 else "different output"

    def failed(self):
        return (any(row["status"] == "failed" for row in self.rows)
                or not all(control["detected"] for control in self.controls)
                or any(row["problem"] or row["detected"] != row["mutants"] for row in self.mutations))

    def write(self):
        summary = {"platform": sys.platform, "versions": self.versions, "configurations": self.rows,
                   "controls": self.controls, "mutations": self.mutations, "failed": self.failed()}
        (self.output / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
        lines = ["| configuration | status | tests | hosted C | freestanding C | narrow size_t | documents | detail |",
                 "|---|---|---|---|---|---|---|---|"]
        for row in self.rows:
            cells = [row.get(key, "-") for key in ("passed", "hosted", "freestanding", "narrow", "documents")]
            lines.append("| " + " | ".join(map(str, [f"`{row['configuration']}`", row["status"], *cells,
                                                      row["detail"].replace("|", "/")])) + " |")
        lines += ["", "| negative control | expected report | detected |", "|---|---|---|"]
        lines += [f"| `{row['configuration']}` | {row['expected']} | {row['detected']} |" for row in self.controls]
        lines += ["", "| removed | C | detected | evidence |", "|---|---|---|---|"]
        lines += [f"| {row['mutation']} | {row['unit']} | {row['detected']}/{row['mutants']} | "
                  f"{(row['problem'] or row.get('evidence', '')).replace('|', '/')} |" for row in self.mutations]
        counts = {status: sum(row["status"] == status for row in self.rows)
                  for status in ("passed", "failed", "unavailable")}
        lines += ["", ", ".join(f"{status}: {count}" for status, count in counts.items()), ""]
        lines += [f"- `{path}`: {version}" for path, version in self.versions.items()]
        (self.output / "summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print("\n".join(lines))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("output", type=Path, help="new directory for the logs")
    parser.add_argument("--jobs", type=int, default=4, help="configurations to run at the same time")
    options = parser.parse_args()
    output = options.output.resolve()
    output.mkdir(parents=True)
    matrix = Matrix(output, options.jobs)
    ready = [prepared for item in matrix.configurations() if (prepared := matrix.prepare(*item))]
    with ThreadPoolExecutor(options.jobs) as pool:
        list(pool.map(lambda prepared: matrix.run(*prepared), ready))
        matrix.check_counts()
        matrix.mutate(pool)
    matrix.write()
    return 1 if matrix.failed() else 0


if __name__ == "__main__":
    sys.exit(main())
