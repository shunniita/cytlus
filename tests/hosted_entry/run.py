"""公開CLIのhosted起動契約を実CとClang cross-target IRで検証する。"""

import argparse
from datetime import datetime, timezone
from functools import partial
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tests/test_support"))
from cargo_artifact import cytlusc_executable

STANDARDS = ("c99", "c11", "c17", "c23")
SUITES = ("runtime", "nonreturn", "names", "source-names", "boundaries")
RUNTIME = {"unit_fall": ("unit", 1), "unit_branch": ("unit", 2), "i32": ("i32", 3),
           "unit_explicit": ("unit_explicit", 1), "wide": ("i32", 4), "recursive": ("recursive", 5),
           "closure_wide": ("closure_wide", 6)}
ABI_RESULTS = {"internal_names": (29, 28), "conditional_abi": (29, 29), "closure_slice": (115, 114),
               "closure_pattern": (23, 22)}
NONRETURN = {"block_body": (True, ["HOST_STARTED", "MARK:1", "BLOCK_STARTED"]),
             "block_defer": (True, ["HOST_STARTED", "MARK:1", "BLOCK_STARTED"]),
             "infinite": (True, ["HOST_STARTED", "MARK:1"]),
             "stop": (False, ["HOST_STARTED", "MARK:1"]),
             "exit": (False, ["HOST_STARTED", "MARK:1", "EXIT_STARTED"])}
FIXED_DIAGNOSTICS = {"fixed_root": "fixed_root.cyt:1:15", "fixed_export": "retained.cyt:1:18",
                     "library": "library.cyt:1:14", "unit_fixed": "unit_fixed.cyt:1:15"}
NAME_CASES = ("dropped_main", "freestanding", "portable_library")
UNIT_ERRORS = ("unit_bare_return",)
UNIT_RETURNS = {"unit_value_return": 1}
VALUES = (-2147483648, -65536, -32769, -32768, -32767, -1, 0, 1, 7, 29,
          32766, 32767, 32768, 65536, 2147483647)
SPECIAL_NAMES = {
    "normal": "folder/root.cyt",
    "windows": "C:\\folder\\root.cyt",
    "escaped": 'root"\\??/\r\n#error INJECTED\n.cyt',
    "control": "root\0\u0085.cyt",
    "colons": "root:2147483648:15.cyt",
}
SPECIAL_DISPLAY = {
    "normal": "folder/root.cyt",
    "windows": r"C:\\folder\\root.cyt",
    "escaped": r'root\"\\\?\?/\\015\\012#error INJECTED\\012.cyt',
    "control": r"root\\000\\302\\205.cyt",
    "colons": "root:2147483648:15.cyt",
}
SPECIAL_REPORTED = {
    "normal": "folder/root.cyt",
    "windows": r"C:\folder\root.cyt",
    "escaped": 'root"\\??/\\015\\012#error INJECTED\\012.cyt',
    "control": r"root\000\302\205.cyt",
    "colons": "root:2147483648:15.cyt",
}
CFLAGS = ("-pedantic-errors", "-Wall", "-Wextra", "-Werror=implicit-function-declaration",
          "-Werror=unused-function")


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def errors(text):
    return len(re.findall(r"(?m)^.*?:\d+:\d+: (?:fatal )?error:", text))


class Runner:
    def __init__(self, args):
        self.args = args
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
        self.output = Path(args.output).resolve() if args.output else ROOT / "target/hosted-entry-task6" / stamp
        self.output.mkdir(parents=True, exist_ok=False)
        self.observations = []
        self.generated = {}
        self.macro_cache = {}
        self.compilers = {name: shutil.which(getattr(args, name)) for name in ("gcc", "clang")}
        self.cli = Path(args.cytlusc).resolve() if args.cytlusc else None
        self.lanes = self.select_lanes()
        self.metadata = {"baseline_head": None, "mode": "compact" if args.compact else "matrix",
                         "arguments": vars(args), "compilers": self.compilers,
                         "native_lanes": [{"compiler": cc, "standard": std, "optimization": opt} for cc, std, opt in self.lanes],
                         "limitations": ["Cross-target observations are LLVM IR, not physical execution.",
                             "The independent header shim is not a full target SDK.",
                             "Only source-name serialization uses the public compile API helper."]}

    def select_lanes(self):
        if self.args.compact:
            selected = [("gcc", "c99", "O0"), ("clang", "c23", "O2")]
        else:
            selected = [(cc, std, opt) for cc in self.compilers for std in STANDARDS for opt in ("O0", "O2")]
        return [(cc, std, opt) for cc, std, opt in selected
                if (not self.args.compiler or cc in self.args.compiler)
                and (not self.args.standard or std in self.args.standard)
                and (not self.args.optimization or opt in self.args.optimization)]

    def command(self, label, arguments, *, stdin=None, timeout=30):
        stem = self.output / re.sub(r"[^A-Za-z0-9_.-]", "_", label)
        argv = [str(argument) for argument in arguments]
        started = time.monotonic()
        result = {"arguments": argv, "working_directory": str(ROOT), "timeout_seconds": timeout,
                  "started": True, "timed_out": False}
        try:
            process = subprocess.run(argv, cwd=ROOT, input=stdin, capture_output=True, timeout=timeout)
            out, err = process.stdout, process.stderr
            result["exit_code"] = process.returncode
        except subprocess.TimeoutExpired as error:
            out, err = error.stdout or b"", error.stderr or b""
            result.update(timed_out=True, exit_code=None)
        except OSError as error:
            out, err = b"", str(error).encode()
            result.update(started=False, exit_code=None)
        result["elapsed_seconds"] = time.monotonic() - started
        stem.with_suffix(".stdout").write_bytes(out)
        stem.with_suffix(".stderr").write_bytes(err)
        stem.with_suffix(".json").write_text(json.dumps(result, indent=2), encoding="utf-8")
        result.update(stdout=out, stderr=err)
        return result

    def completed(self, result, label):
        require(result["started"] and not result["timed_out"] and result["exit_code"] == 0,
                f"{label}: exit={result['exit_code']} timeout={result['timed_out']}\n"
                + result["stderr"].decode("utf-8", "replace"))
        return result["stdout"]

    def observe(self, name, operation):
        try:
            detail = operation()
            self.observations.append({"name": name, "passed": True, "detail": detail})
            print(f"PASS {name}", flush=True)
        except (AssertionError, ValueError, OSError) as error:
            self.observations.append({"name": name, "passed": False, "detail": str(error)})
            print(f"FAIL {name}: {error}", flush=True)

    def chosen(self, name):
        return not self.args.case or name in self.args.case

    def setup(self):
        require(all(self.compilers.values()), "gcc and clang must be available; use --gcc/--clang")
        revision = self.command("revision", ["git", "rev-parse", "HEAD"])
        self.metadata["baseline_head"] = self.completed(revision, "revision").decode().strip()
        status = self.command("worktree", ["git", "status", "--porcelain", "--untracked-files=all"])
        self.completed(status, "worktree status")
        if self.cli is None:
            build = self.command("cargo-build", [self.args.cargo, "build", "--offline", "--bin", "cytlusc",
                                                  "--message-format=json-render-diagnostics"], timeout=180)
            self.cli = cytlusc_executable(self.completed(build, "cargo build").decode())
        require(self.cli.is_file(), f"missing CLI: {self.cli}")
        self.metadata["cytlusc"] = {"path": str(self.cli), "sha256": digest(self.cli)}
        self.metadata["input_hashes"] = {str(path.relative_to(ROOT)): digest(path)
                                          for path in HERE.rglob("*") if path.is_file() and "__pycache__" not in path.parts}
        for name, compiler in self.compilers.items():
            self.completed(self.command(f"{name}-version", [compiler, "--version"]), f"{name} version")
        require(self.lanes or self.args.suite == ["boundaries"], "no native C lanes selected")

    def generate(self, name, *, freestanding=False):
        key = name + ("-freestanding" if freestanding else "")
        if key not in self.generated:
            arguments = [self.cli]
            if freestanding:
                arguments.append("--freestanding")
            arguments.append((HERE / "cases" / f"{name}.cyt").as_posix())
            result = self.command(f"cli-{key}", arguments)
            c = self.completed(result, f"CLI {key}")
            require(not result["stderr"], f"CLI {key} wrote stderr")
            path = self.output / f"{key}-generated.c"
            path.write_bytes(c)
            self.generated[key] = path
        return self.generated[key]

    def observed(self, path, label):
        text = path.read_text(encoding="utf-8")
        require(text.count("int main(void) {") == 1, "exactly one startup definition is required")
        renamed = self.output / f"{label}-observed.c"
        renamed.write_text(text.replace("int main(void) {", "int cytlus_observed_startup(void) {"), encoding="utf-8")
        return renamed

    def build(self, label, cc, std, opt, sources, definitions=()):
        executable = self.output / (label + (".exe" if os.name == "nt" else ".out"))
        arguments = [self.compilers[cc], f"-std={std}", f"-{opt}", *CFLAGS,
                     *(f"-D{value}" for value in definitions), *sources, "-o", executable]
        result = self.command(label + "-build", arguments)
        self.completed(result, label + " build")
        return executable

    def runtime_case(self, name, cc, std, opt):
        fixture, scenario = RUNTIME[name]
        label = f"runtime-{name}-{cc}-{std}-{opt}"
        source = self.observed(self.generate(fixture), label)
        definitions = [f"SCENARIO={scenario}"]
        if self.args.negative_control and name == "unit_fall":
            definitions.append("NEGATIVE_CONTROL=1")
        executable = self.build(label, cc, std, opt, [source, HERE / "observer.c"], definitions)
        self.completed(self.command(label + "-run", [executable]), label + " run")
        return {"fixture": fixture, "oracle": "observer.c", "scenario": scenario}

    def unit_return_case(self, name, cc, std, opt):
        label = f"runtime-{name}-{cc}-{std}-{opt}"
        source = self.observed(self.generate(name), label)
        driver = self.output / f"{label}-driver.c"
        expected = UNIT_RETURNS[name]
        driver.write_text(f"""int cytlus_observed_startup(void);
static unsigned calls;
void noop(void) {{ ++calls; }}
int main(void) {{
    int status = cytlus_observed_startup();
    return status != 0 || calls != {expected};
}}
""", encoding="utf-8")
        executable = self.build(label, cc, std, opt, [source, driver])
        self.completed(self.command(label + "-run", [executable]), label + " run")
        return {"fixture": name, "oracle": driver.name, "startup_exit": 0, "noop_calls": expected}

    def nonreturn_case(self, name, cc, std, opt):
        label = f"nonreturn-{name}-{cc}-{std}-{opt}"
        source = self.observed(self.generate(name), label)
        executable = self.build(label, cc, std, opt, [source, HERE / "nonreturn.c"])
        result = self.command(label + "-run", [executable], timeout=self.args.nonreturn_timeout)
        timeout, trace = NONRETURN[name]
        actual = result["stdout"].decode("utf-8", "replace").splitlines()
        require(result["started"] and actual == trace, f"processing marker/trace mismatch: {actual!r}")
        require(result["timed_out"] == timeout, f"wrong termination: {result['exit_code']}, timeout={result['timed_out']}")
        if not timeout:
            require(result["exit_code"] != 0, "nonreturn operation completed normally")
            if name == "exit":
                require(result["exit_code"] == 23, "C external exit status changed")
        require(b"UNEXPECTED_RETURN" not in result["stdout"], "startup returned after a nonreturn operation")
        return {"trace": actual, "termination": "timeout after marker" if timeout else "nonzero process termination"}

    def macro_defined(self, cc, std, name):
        key = (cc, std, name)
        if key not in self.macro_cache:
            probe = f"#include <limits.h>\n#ifdef {name}\nCYTLUS_MACRO_PRESENT\n#endif\n".encode()
            result = self.command(f"macro-{cc}-{std}-{name}-limits", [self.compilers[cc], f"-std={std}", "-E", "-P", "-x", "c", "-"], stdin=probe)
            output = self.completed(result, "target header macro probe")
            self.macro_cache[key] = b"CYTLUS_MACRO_PRESENT" in output
        return self.macro_cache[key]

    def abi_case(self, name, cc, std, opt, source=None, display=None, reported=None):
        label = f"abi-{name}-{cc}-{std}-{opt}"
        generated = source or self.generate(name)
        startup, direct = ABI_RESULTS["conditional_abi" if source is not None else name]
        definitions = [f"EXPECTED_STARTUP={startup}", f"EXPECTED_DIRECT={direct}"]
        conditional = name == "conditional_abi" or source is not None
        if conditional:
            definitions.append("FIXED_ABI=1")
        if conditional and self.macro_defined(cc, std, "LONG_WIDTH"):
            result = self.command(label + "-guard", [self.compilers[cc], f"-std={std}", *CFLAGS, "-fsyntax-only", generated])
            diagnostic = result["stderr"].decode("utf-8", "replace")
            require(result["started"] and not result["timed_out"] and result["exit_code"] != 0, "active target macro did not fail")
            require(errors(diagnostic) == 1, f"expected exactly one positioned C diagnostic:\n{diagnostic}")
            require("LONG_WIDTH" in diagnostic and "conflicts with <limits.h>" in diagnostic, diagnostic)
            expected = (display if display is not None else (HERE / "cases/conditional_abi.cyt").as_posix()) + ":1:15"
            require(expected in diagnostic, f"original declaration position missing: {expected!r}\n{diagnostic}")
            c_source = reported if reported is not None else (HERE / "cases/conditional_abi.cyt").as_posix()
            c_position = c_source + ":1:"
            prefix = rf"(?m)^{re.escape(c_source)}:1:[1-9]\d*: (?:fatal )?error:"
            require(re.search(prefix, diagnostic) is not None,
                    f"C diagnostic header did not point to original source line: {c_position!r}\n{diagnostic}")
            return {"target_macro": "defined", "diagnostics": 1, "position": expected, "C_position": c_position}
        observed = self.observed(generated, label)
        executable = self.build(label, cc, std, opt, [observed, HERE / "abi_host.c"], definitions)
        self.completed(self.command(label + "-run", [executable]), label + " run")
        return {"target_macro": "not defined" if conditional else "internal names renamed", "startup": startup,
                "direct": direct, "translation_units": 2}

    def fixed_diagnostics(self, name):
        result = self.command(f"cli-{name}", [self.cli, (HERE / "cases" / f"{name}.cyt").as_posix()])
        diagnostic = result["stderr"].decode("utf-8", "replace")
        require(result["exit_code"] == 1 and not result["stdout"], "fixed-name CLI failure must exit 1 with empty stdout")
        require(diagnostic.count("error:") == 1 and "CHAR_BIT" in diagnostic and "limits.h" in diagnostic, diagnostic)
        position = FIXED_DIAGNOSTICS[name]
        require(position in diagnostic, f"fixed declaration position missing: {diagnostic}")
        return {"diagnostics": 1, "position": position, "stdout_bytes": 0, "exit": 1}

    def unit_return_diagnostics(self, name):
        path = HERE / "cases" / f"{name}.cyt"
        source = path.read_text(encoding="utf-8")
        offset = source.index(";")
        message = "expected an expression, found `;`"
        prefix = source[:offset]
        position = f"{name}.cyt:{prefix.count(chr(10)) + 1}:{len(prefix.rsplit(chr(10), 1)[-1]) + 1}"
        result = self.command(f"cli-{name}", [self.cli, path.as_posix()])
        diagnostic = result["stderr"].decode("utf-8", "replace")
        require(result["started"] and not result["timed_out"] and result["exit_code"] == 1 and not result["stdout"],
                "Unit return rejection must exit 1 with empty stdout")
        require(diagnostic.count("error:") == 1 and message in diagnostic and position in diagnostic,
                f"existing Unit return diagnostic/position changed: {diagnostic}")
        return {"diagnostics": 1, "position": position, "message": message, "stdout_bytes": 0, "exit": 1}

    def exempt_case(self, name, cc, std, opt):
        label = f"names-{name}-{cc}-{std}-{opt}"
        source = self.generate(name, freestanding=name == "freestanding")
        c = source.read_text(encoding="utf-8")
        if name == "dropped_main":
            require("CHAR_BIT" not in c and "LONG_WIDTH" not in c, "unretained extern was emitted")
            executable = self.build(label, cc, std, opt, [source])
            result = self.command(label + "-run", [executable])
            require(result["exit_code"] == 5 and not result["timed_out"], "small native startup status changed")
        else:
            require("#include <limits.h>" not in c and "defined(LONG_WIDTH)" not in c, "startup limits policy leaked")
            if name == "freestanding":
                require("bool main(i32 value)" in c and "cytlus_entry_body" not in c, "freestanding signature changed")
                result = self.command(label + "-syntax", [self.compilers[cc], f"-std={std}", *CFLAGS, "-ffreestanding", "-fsyntax-only", source])
                self.completed(result, label)
            else:
                executable = self.build(label, cc, std, opt, [source, HERE / "abi_host.c"], ["LIBRARY_MODE=1"])
                self.completed(self.command(label + "-run", [executable]), label + " run")
        return {"fixture": name, "startup_policy_exempt": name != "dropped_main"}

    def source_name_helper(self):
        manifest = self.output / "api-helper/Cargo.toml"
        manifest.parent.mkdir()
        manifest.write_text('[package]\nname = "hosted-entry-source-name-probe"\nversion = "0.0.0"\nedition = "2024"\n'
                            '[dependencies]\ncytlus = { path = ' + json.dumps(ROOT.as_posix()) + ' }\n'
                            '[[bin]]\nname = "hosted-entry-source-name-probe"\npath = ' + json.dumps((HERE / "source_name.rs").as_posix()) + '\n', encoding="utf-8")
        result = self.command("api-helper-build", [self.args.cargo, "build", "--offline", "--manifest-path", manifest,
                              "--target-dir", ROOT / "target", "--message-format=json-render-diagnostics"], timeout=180)
        output = self.completed(result, "source-name API helper build").decode()
        binaries = [message["executable"] for line in output.splitlines() if line.strip()
                    for message in [json.loads(line)] if message.get("executable")
                    and message.get("target", {}).get("name") == "hosted-entry-source-name-probe"]
        require(len(binaries) == 1, "expected one API helper Cargo artifact")
        self.metadata["source_name_helper"] = {"path": binaries[0], "sha256": digest(binaries[0]), "dependencies": "local Cytlus only"}
        return binaries[0]

    def source_names(self):
        helper = self.source_name_helper()
        for name, original in SPECIAL_NAMES.items():
            meta = self.output / f"source-{name}.name"
            result = self.command(f"source-{name}-generate", [helper, HERE / "cases/conditional_abi.cyt", name, meta])
            c = self.completed(result, "special source-name generation")
            require(meta.read_bytes() == original.encode(), "source-name helper fixture drift")
            generated = self.output / f"source-{name}.c"
            generated.write_bytes(c)
            require(len(re.findall(rb"(?m)^#error ", c)) == 1 and len(re.findall(rb"(?m)^#line ", c)) == 1,
                    "directive injection or missing source guard")
            require(b"\0" not in c and b"\r" not in c, "raw control character in generated directive")
            line = next(line for line in c.decode("utf-8").splitlines() if line.startswith("#line "))
            require(line == f'#line 1 "{SPECIAL_DISPLAY[name]}"', f"source-derived directive expectation failed: {line!r}")
            require((SPECIAL_DISPLAY[name] + ":1:15").encode() in c, "source-derived error position was not serialized")
            for cc, std, opt in self.lanes:
                self.observe(f"source-name/{name}/{cc}/{std}/{opt}",
                             lambda cc=cc, std=std, opt=opt, name=name: self.abi_case(name, cc, std, opt, generated, SPECIAL_DISPLAY[name], SPECIAL_REPORTED[name]))

    def constant_return(self, ir, function):
        body = re.search(rf"(?ms)^define [^\n]* @{function}\([^)]*\)[^\n]*\{{(.*?)^\}}", ir)
        require(body is not None, f"missing LLVM function {function}")
        returned = re.findall(r"\bret i(\d+) (-?\d+)\b", body.group(1))
        require(len(returned) == 1, f"{function} did not fold to one independent observable constant")
        width, value = map(int, returned[0])
        value %= 1 << width
        if value >= 1 << (width - 1):
            value -= 1 << width
        return width, value

    def mutation(self, c, mode):
        if mode == "valid":
            return c
        if mode == "unchecked":
            mutated, count = re.subn(r"if\s*\(\s*\w+\s*[<>]\s*INT_(?:MIN|MAX)\s*\)\s*\{\s*return EXIT_FAILURE;\s*\}", "", c)
        elif mode == "exclusive":
            require(c.count(" < INT_MIN)") == 1 and c.count(" > INT_MAX)") == 1, "expected both emitted bound checks")
            mutated, count = c.replace(" < INT_MIN)", " <= INT_MIN)").replace(" > INT_MAX)", " >= INT_MAX)"), 2
        else:
            count = c.count("return EXIT_FAILURE;")
            mutated = c.replace("return EXIT_FAILURE;", "return 1;")
        require(count == 2, f"{mode} mutation must change both actual generated checks")
        return mutated

    def cross_flags(self, target, standard):
        return [self.compilers["clang"], f"--target={target}", f"-std={standard}", "-O2", "-ffreestanding",
                "-nostdinc", "-I", HERE / "shim", "-pedantic-errors", "-S", "-emit-llvm"]

    def calibrate_target(self, target, bits, standard):
        label = f"calibrate-{target}-{standard}"
        result = self.command(label, [*self.cross_flags(target, standard), HERE / "cross_probe.c", "-o", "-"])
        ir = self.completed(result, label).decode()
        expected = {"cytlus_int_bits": bits, "cytlus_i32_bits": 32, "cytlus_i32_signed": 1,
                    "cytlus_i32_min": -2147483648, "cytlus_i32_max": 2147483647,
                    "cytlus_int_min": -(1 << (bits - 1)), "cytlus_int_max": (1 << (bits - 1)) - 1}
        for name, value in expected.items():
            definition = re.search(rf"@{name}\s*=.*?constant i\d+ (-?\d+)\b", ir)
            require(definition is not None and int(definition.group(1)) == value, f"target ABI calibration failed: {name} expected {value}")
        return expected

    def cross_row(self, generated, target, bits, standard, mode, value, fixture="i32"):
        label = f"ir-{fixture}-{target}-{standard}-{mode}-{value}"
        c = self.mutation(generated, mode)
        hooks = f"\nvoid mark(int32_t n) {{ (void)n; }}\nvoid bump(void) {{}}\nint32_t next_value(void) {{ return (int32_t)({value}LL); }}\n"
        source = self.output / f"{label}.c"
        source.write_text(c + hooks, encoding="utf-8")
        result = self.command(label, [*self.cross_flags(target, standard), source, "-o", "-"])
        ir = self.completed(result, label).decode()
        main_bits, actual = self.constant_return(ir, "main")
        direct_bits, direct = self.constant_return(ir, "call_entry")
        lower, upper = -(1 << (bits - 1)), (1 << (bits - 1)) - 1
        expected = value if lower <= value <= upper else 73
        require(main_bits == bits and direct_bits == 32, "LLVM return widths do not match calibrated target ABI")
        require(direct == value, f"direct Cytlus call lost i32 value {value}: {direct}")
        return {"input": value, "startup": actual, "expected_startup": expected,
                "direct": direct, "matches": actual == expected, "main_bits": bits}

    def boundary_target(self, target, bits, standard):
        calibration = self.calibrate_target(target, bits, standard)
        generated = self.generate("i32").read_text(encoding="utf-8")
        modes = ("valid", "unchecked", "exclusive", "failure_literal") if bits == 16 else ("valid",)
        records = []
        for mode in modes:
            rows = [self.cross_row(generated, target, bits, standard, mode, value) for value in VALUES]
            mismatches = [row["input"] for row in rows if not row["matches"]]
            records.append({"mode": mode, "rows": rows, "mismatches": mismatches})
            if mode == "valid":
                require(not mismatches, f"generated startup disagrees with integer oracle: {mismatches}")
            elif mode == "exclusive":
                require(-32768 in mismatches and 32767 in mismatches, "endpoint rejection negative control was not detected")
            else:
                require(-32769 in mismatches and 32768 in mismatches, f"{mode} negative control was not detected")
        closure = self.generate("closure_wide").read_text(encoding="utf-8")
        closure_row = self.cross_row(closure, target, bits, standard, "valid", 65536, "closure_wide")
        require(closure_row["matches"], "closure call and startup returned the wrong wide result")
        result = {"target": target, "standard": standard, "calibration": calibration, "closure_wide": closure_row,
                  "observations": records, "method": "whole public-CLI generated C + independent hooks/shim -> optimized target LLVM IR",
                  "not_measured": ["physical device execution", "full target SDK build/link"]}
        (self.output / f"boundaries-{target}-{standard}.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
        return result

    def native_checks(self, suites):
        groups = (("runtime", "runtime", RUNTIME, self.runtime_case),
                  ("runtime", "runtime", UNIT_RETURNS, self.unit_return_case),
                  ("runtime", "ABI", ABI_RESULTS, self.abi_case),
                  ("nonreturn", "nonreturn", NONRETURN, self.nonreturn_case),
                  ("names", "names", NAME_CASES, self.exempt_case))
        for suite, prefix, cases, operation in groups:
            if suite not in suites:
                continue
            for name in cases:
                if not self.chosen(name):
                    continue
                for cc, std, opt in self.lanes:
                    self.observe(f"{prefix}/{name}/{cc}/{std}/{opt}", partial(operation, name, cc, std, opt))

    def boundary_checks(self):
        standards = [std for std in ("c99", "c23") if not self.args.standard or std in self.args.standard]
        if self.args.compact:
            standards = standards[:1]
        for target, bits in (("msp430-none-elf", 16), ("x86_64-unknown-linux-gnu", 32)):
            for standard in standards:
                self.observe(f"boundaries/{target}/{standard}", partial(self.boundary_target, target, bits, standard))

    def execute(self):
        self.setup()
        suites = self.args.suite or (list(SUITES) if not self.args.case else ["runtime", "nonreturn", "names"])
        self.native_checks(suites)
        if "names" in suites:
            for name in FIXED_DIAGNOSTICS:
                if self.chosen(name):
                    self.observe(f"diagnostic/{name}", lambda name=name: self.fixed_diagnostics(name))
            for name in UNIT_ERRORS:
                if self.chosen(name):
                    self.observe(f"diagnostic/{name}", lambda name=name: self.unit_return_diagnostics(name))
        if "source-names" in suites:
            self.source_names()
        if "boundaries" in suites:
            self.boundary_checks()

    def finish(self):
        failed = sum(not observation["passed"] for observation in self.observations)
        if not self.observations:
            self.observations.append({"name": "selection", "passed": False, "detail": "no checks executed"})
            failed = 1
        summary = {**self.metadata, "failed": failed, "passed": len(self.observations) - failed,
                   "observations": self.observations,
                   "generated_hashes": {name: digest(path) for name, path in self.generated.items()}}
        (self.output / "summary.json").write_text(json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"{'FAIL' if failed else 'PASS'}: {len(self.observations)} observations, {failed} failures; {self.output}", flush=True)
        print(f"合計: {len(self.observations)} PASS: {len(self.observations) - failed} FAIL: {failed} SKIP: 0", flush=True)
        return 1 if failed else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compact", action="store_true", help="GCC C99/O0 + Clang C23/O2; C99 cross-target IR")
    parser.add_argument("--cargo", default="cargo")
    parser.add_argument("--cytlusc", help="explicit public CLI executable; skips the CLI build")
    parser.add_argument("--gcc", default="gcc")
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--compiler", action="append", choices=("gcc", "clang"))
    parser.add_argument("--standard", action="append", choices=STANDARDS)
    parser.add_argument("--optimization", action="append", choices=("O0", "O2"))
    parser.add_argument("--suite", action="append", choices=SUITES)
    parser.add_argument("--case", action="append", choices=tuple(RUNTIME) + tuple(UNIT_RETURNS) + tuple(NONRETURN)
                        + tuple(FIXED_DIAGNOSTICS) + NAME_CASES + UNIT_ERRORS + tuple(ABI_RESULTS))
    parser.add_argument("--nonreturn-timeout", type=float, default=0.5)
    parser.add_argument("--output", help="new evidence directory; default target/hosted-entry-task6/<timestamp>")
    parser.add_argument("--negative-control", action="store_true", help="break the independent Unit trace oracle; expected runner exit 1")
    args = parser.parse_args()
    if not math.isfinite(args.nonreturn_timeout) or args.nonreturn_timeout <= 0:
        parser.error("--nonreturn-timeout must be positive and finite")
    if args.negative_control and ((args.case and "unit_fall" not in args.case) or (args.suite and "runtime" not in args.suite)):
        parser.error("--negative-control requires runtime/unit_fall")
    runner = Runner(args)
    try:
        runner.execute()
    except (AssertionError, ValueError, OSError) as error:
        runner.observations.append({"name": "setup", "passed": False, "detail": str(error)})
        print(f"FAIL setup: {error}", flush=True)
    return runner.finish()


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    sys.exit(main())
