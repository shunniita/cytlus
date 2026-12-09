"""Run the saturation guide, mathematical oracle, effects and AVR checks."""

import argparse
import hashlib
import itertools
import json
from pathlib import Path
import subprocess
from datetime import datetime, timezone


ROOT = Path(__file__).resolve().parents[2]
PROFILES = ("hosted", "freestanding")
STANDARDS = ("c99", "c11", "c17", "c23")
OPTIMIZATIONS = ("-O0", "-O2")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write(path, text):
    path.write_text(text, encoding="utf-8", newline="\n")
    return path


def literal(value, signed):
    if value < 0:
        return f"(-INT64_C({-value - 1}) - 1)"
    return f"{'INT' if signed else 'UINT'}64_C({value})"


def mathematical_inputs(corrupt_constant=False):
    declarations, comparisons, tables = [], [], []
    constant_checks = runtime_checks = 0
    for bits, signed in itertools.product((8, 16, 32, 64), (True, False)):
        ty = ("i" if signed else "u") + str(bits)
        upper = (1 << (bits - int(signed))) - 1
        lower = -(1 << (bits - 1)) if signed else 0
        boundaries = sorted({x for x in (lower, lower + 1, -2, -1, 0, 1, 2,
                                       upper // 2, upper // 2 + 1, upper - 1, upper)
                             if lower <= x <= upper})
        for op in ("add", "sub"):
            declarations.append(f"#[export] fn check_{op}_{ty}(a: {ty}, b: {ty}) -> {ty} {{ return saturating_{op}(a, b); }}")
        for left, right in itertools.product(boundaries, repeat=2):
            for op, value in (("add", left + right), ("sub", left - right)):
                expected = min(upper, max(lower, value))
                name = f"VALUE_{constant_checks}"
                declarations.append(f"const {name}: {ty} = saturating_{op}({left}{ty}, {right}{ty});")
                if corrupt_constant and constant_checks == 0:
                    expected += 1
                comparisons.append(f"if {name} != {expected}{ty} {{ return 1; }}")
                constant_checks += 1
        operands = range(lower, upper + 1) if bits == 8 else boundaries
        rows = [(left, right, min(upper, max(lower, left + right)),
                 min(upper, max(lower, left - right)))
                for left, right in itertools.product(operands, repeat=2)]
        tables.append((ty, signed, rows))
        runtime_checks += len(rows) * 2
    declarations.append("#[export] fn check_constants() -> i32 {\n" + "\n".join(comparisons) + "\nreturn 0;\n}")
    return "\n".join(declarations) + "\n", tables, constant_checks, runtime_checks


def math_caller(tables, corrupt_runtime=False):
    lines = ["#include <stdio.h>", "int main(void) {", "if (check_constants() != 0) return 3;"]
    for index, (ty, signed, rows) in enumerate(tables):
        lines.append(f"{{ static const {ty} cases[][4] = {{")
        for row_index, row in enumerate(rows):
            if corrupt_runtime and index == 0 and row_index == 0:
                row = (*row[:2], row[2] + 1, row[3])
            lines.append("{" + ",".join(literal(x, signed) for x in row) + "},")
        lines.append("};")
        lines.append(f"for (unsigned long row = 0; row < {len(rows)}UL; ++row) {{ const {ty} *p = cases[row];")
        for column, op in enumerate(("add", "sub"), start=2):
            lines.append(f'if (check_{op}_{ty}(p[0], p[1]) != p[{column}]) {{ fprintf(stderr, "{ty} {op} row %lu\\n", row); return 1; }}')
        lines.append("}}")
    lines.append("return 0;\n}\n")
    return "\n".join(lines)


class Matrix:
    def __init__(self, args):
        self.args = args
        self.output = args.output.resolve()
        self.output.mkdir(parents=True, exist_ok=False)
        self.records = []
        self.report = {"started_utc": datetime.now(timezone.utc).isoformat(),
                       "cli": str(args.cytlusc), "cli_sha256": digest(args.cytlusc),
                       "sections": args.sections, "records": self.records,
                       "inputs": {str(path.relative_to(ROOT)): digest(path) for path in (
                           Path(__file__), ROOT / "docs/LANGUAGE_SPEC.md",
                           ROOT / "tests/saturating/runtime.cyt", ROOT / "tests/saturating/effects.c")}}

    def run(self, name, command, expected=0):
        command = [str(arg) for arg in command]
        log = {"command": command, "cwd": str(ROOT), "expected_exit": expected}
        try:
            result = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=self.args.timeout)
            log.update(exit=result.returncode, stdout=result.stdout.decode(errors="replace"),
                       stderr=result.stderr.decode(errors="replace"))
        except subprocess.TimeoutExpired as error:
            log.update(timed_out=True, stdout=(error.stdout or b"").decode(errors="replace"),
                       stderr=(error.stderr or b"").decode(errors="replace"))
            raise
        finally:
            write(self.output / f"{name}.json", json.dumps(log, indent=2))
        if result.returncode != expected:
            raise RuntimeError(f"{name}: exit {result.returncode}, expected {expected}; see {self.output / (name + '.json')}")
        return result.stdout

    def generate(self, name, source, profile):
        flags = ["--freestanding"] if profile == "freestanding" else []
        c = self.run(name + "-generate", [self.args.cytlusc, *flags, source])
        path = self.output / f"{name}.c"
        path.write_bytes(c)
        self.report.setdefault("generated", {})[name] = {"source_sha256": digest(source), "c_sha256": digest(path)}
        return path

    def execute(self, name, source, compiler, standard, optimization, profile, expected=0, support=None):
        lane = f"{name}-{profile}-{compiler}-{standard}-{optimization[1:]}"
        executable = self.output / f"{lane}.exe"
        flags = ["-ffreestanding"] if profile == "freestanding" else []
        command = [getattr(self.args, compiler), f"-std={standard}", optimization, *flags,
                   "-Wall", "-Wextra", "-Werror", "-pedantic-errors", source]
        if support:
            command.append(support)
        self.run(lane + "-compile", [*command, "-o", executable])
        self.run(lane + "-run", [executable], expected)
        self.records.append({"case": name, "profile": profile, "compiler": compiler,
                             "standard": standard, "optimization": optimization,
                             "expected_exit": expected, "exit": expected,
                             "c_sha256": digest(source)})

    def lanes(self, name, source, profile, expected=0, support=None):
        for compiler, standard, optimization in itertools.product(("gcc", "clang"), STANDARDS, OPTIMIZATIONS):
            self.execute(name, source, compiler, standard, optimization, profile, expected, support)
        print(f"{name} {profile}: 16 lanes passed", flush=True)

    def guide(self):
        document = (ROOT / "docs/LANGUAGE_SPEC.md").read_text(encoding="utf-8")
        marker = "<!-- saturating-guide: lighting-sensor -->"
        assert document.count(marker) == 1
        code = document.split(marker)[1].split("```cytlus", 1)[1].split("```", 1)[0].strip()
        source = write(self.output / "guide.cyt", code + "\n")
        for profile in PROFILES:
            c = self.generate(f"guide-{profile}", source, profile)
            self.lanes("guide", c, profile)

    def math(self):
        code, tables, constant_count, runtime_count = mathematical_inputs()
        source = write(self.output / "math.cyt", code)
        self.report["comparisons_per_math_lane"] = {"constant": constant_count, "runtime": runtime_count}
        for profile in PROFILES:
            generated = self.generate(f"math-{profile}", source, profile)
            combined = write(self.output / f"math-{profile}-caller.c", generated.read_text(encoding="utf-8") + math_caller(tables))
            self.lanes("math", combined, profile)
        generated = (self.output / "math-hosted.c").read_text(encoding="utf-8")
        control = write(self.output / "runtime-negative.c", generated + math_caller(tables, corrupt_runtime=True))
        self.execute("runtime-negative", control, "gcc", "c11", "-O0", "hosted", 1)
        wrong_code, _, _, _ = mathematical_inputs(corrupt_constant=True)
        wrong_source = write(self.output / "constant-negative.cyt", wrong_code)
        wrong_c = self.generate("constant-negative", wrong_source, "hosted")
        control = write(self.output / "constant-negative-caller.c", wrong_c.read_text(encoding="utf-8") + math_caller(tables))
        self.execute("constant-negative", control, "gcc", "c11", "-O0", "hosted", 3)

    def effects(self):
        support = write(self.output / "effects-support.c", (ROOT / "tests/saturating/effects.c").read_text(encoding="utf-8") + "\nvoid cytlus_trap_handler(void) { on_abort(0); }\n")
        cases = [("effects", ROOT / "tests/saturating/runtime.cyt", 0)]
        for name, expression, history in (
                ("left-trap", "saturating_add(2147483647 + tick(1, 1), tick(2, 1))", 1),
                ("right-trap", "saturating_sub(tick(1, 0), 2147483647 + tick(2, 1))", 12)):
            source = write(self.output / f"{name}.cyt", f'extern "C" fn tick(code: i32, value: i32) -> i32; extern "C" fn install_trap(expected: i32); fn main() -> i32 {{ install_trap({history}); return {expression}; }}\n')
            cases.append((name, source, 43))
        for name, source, expected in cases:
            for profile in PROFILES:
                c = self.generate(f"{name}-{profile}", source, profile)
                self.lanes(name, c, profile, expected, support)

    def avr(self):
        source = self.output / "math.cyt"
        if not source.exists():
            source = write(source, mathematical_inputs()[0])
        c = self.generate("avr-generated", source, "freestanding")
        assertion = '\n#include <limits.h>\n_Static_assert(sizeof(int) * CHAR_BIT == 16, "requires 16-bit int");\n'
        checked = write(self.output / "avr-checked.c", c.read_text(encoding="utf-8") + assertion)
        obj = self.output / "avr.o"
        self.run("avr-compile", [self.args.avr_clang, "--driver-mode=gcc", "--no-default-config",
                                 "--target=avr", "-mmcu=atmega328p", "-ffreestanding", "-std=c11",
                                 "-O2", "-Wall", "-Wextra", "-Werror", "-pedantic-errors", "-c", checked, "-o", obj])
        self.report["avr"] = {"target": "avr", "mcu": "atmega328p", "int_bits": 16,
                              "compile_exit": 0, "executed": False, "object_sha256": digest(obj)}
        print("AVR: compiled actual freestanding C; runtime not executed", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cytlusc", type=Path, required=True)
    parser.add_argument("--gcc", default="gcc")
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--avr-clang", default="clang")
    parser.add_argument("--sections", nargs="+", choices=("guide", "math", "effects", "avr"), default=["guide", "math", "effects", "avr"])
    parser.add_argument("--timeout", type=int, default=60)
    parser.add_argument("--output", type=Path, default=ROOT / "target/test-logs/saturating" / datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
    args = parser.parse_args()
    args.cytlusc = args.cytlusc.resolve(strict=True)
    matrix = Matrix(args)
    try:
        matrix.report["head"] = matrix.run("head", ["git", "rev-parse", "HEAD"]).decode().strip()
        for name in ("gcc", "clang", "avr_clang"):
            matrix.run(name + "-version", [getattr(args, name), "--version"])
        for section in args.sections:
            getattr(matrix, section)()
        matrix.report["status"] = "PASS"
    except Exception:
        matrix.report["status"] = "FAIL"
        raise
    finally:
        matrix.report["finished_utc"] = datetime.now(timezone.utc).isoformat()
        write(matrix.output / "results.json", json.dumps(matrix.report, indent=2))
    print(f"PASS: {len(matrix.records)} executions; evidence: {matrix.output}", flush=True)


if __name__ == "__main__":
    main()
