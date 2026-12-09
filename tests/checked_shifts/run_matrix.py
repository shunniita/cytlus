"""Run the checked-shift fixtures and published example with GCC and Clang."""

import argparse
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import mkdtemp


FIXTURES = Path(__file__).resolve().parent
ROOT = FIXTURES.parents[1]
GUIDE = ROOT / "docs/LANGUAGE_SPEC.md"
ANCHOR = "<!-- checked-shifts-guide: example -->"
LOGS = ROOT / "target/test-logs/checked-shifts"
STANDARDS = {
    "c99": "__STDC_VERSION__ != 199901L",
    "c11": "__STDC_VERSION__ != 201112L",
    "c17": "__STDC_VERSION__ != 201710L",
    "c23": "!defined(__STDC_VERSION__) || __STDC_VERSION__ <= 201710L",
}
PROFILES = {"hosted": [], "freestanding": ["--freestanding"]}
CC_NAMES = ("gcc", "clang")
WARNING_FLAGS = ["-Wall", "-Wextra", "-Werror", "-pedantic-errors"]
FREE_FLAGS = ["-ffreestanding", "-fno-builtin"]
TYPES = ("i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64")
DIRECTIONS = ("shl", "shr")
INPUT_STEMS = {"guide": "g", "matrix": "m", "standalone": "s"}
CONTROL_DIRS = {"value": "v", "trap_leak": "t", "freestanding_include": "i", "guide": "g", "order": "o"}
VALUE_CHANGES = {
    "i8.shl.zero": (["some", "1"], ["some", "0"]),
    "i8.shl.one_at_last": (["some", "-127"], ["some", "-128"]),
    "i8.shl.width": (["some", "0"], ["none"]),
}
ORDER_CASE = "shl_discard_some"
ORDER_TRACE = ["1", "2", "9", "6", "8", "ok"]
REVERSED_ORDER = ["2", "1", "9", "6", "8", "ok"]
TRAP_SYMBOL = "cytlus_trap_handler"
EXTRA_INCLUDE = "#include <stddef.h>"


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def file_info(path):
    return {"path": str(path), "sha256": sha256(path.read_bytes()).hexdigest()}


def fail(record, check, at, expected, actual):
    record["failures"].append({"check": check, "at": at, "expected": expected, "actual": actual})


def command(record, argv, cwd, *, stdout_path=None, timeout=30):
    entry = {"argv": [str(arg) for arg in argv], "cwd": str(cwd), "timeout_seconds": timeout}
    record["commands"].append(entry)
    try:
        result = subprocess.run(argv, cwd=cwd, capture_output=True, timeout=timeout)
        code, stdout, stderr = result.returncode, result.stdout, result.stderr
    except subprocess.TimeoutExpired as error:
        code, stdout, stderr = None, error.stdout or b"", error.stderr or b""
        entry["error"] = "timeout"
    except OSError as error:
        code, stdout, stderr = None, b"", b""
        entry["error"] = str(error)
    entry.update(exit=code, stderr=stderr.decode("utf-8", errors="surrogateescape"))
    if stdout_path is None:
        entry["stdout"] = stdout.decode("utf-8", errors="surrogateescape")
    else:
        stdout_path.write_bytes(stdout)
        entry["stdout_file"] = file_info(stdout_path)
    return code, stdout, stderr


def build_command(record, argv, cwd, *, generated=None):
    code, stdout, stderr = command(record, argv, cwd, stdout_path=generated)
    valid_stdout = bool(stdout) if generated is not None else not stdout
    if code != 0 or stderr or not valid_stdout:
        observed = {"exit": code, "stdout_bytes": len(stdout), "stderr_bytes": len(stderr)}
        fail(record, "build", len(record["commands"]) - 1, "exit 0 and warning-free output", observed)
        return False
    return True


def configs(control=None):
    profiles = ["freestanding"] if control == "freestanding_include" else PROFILES
    return product(CC_NAMES, STANDARDS, ("-O0", "-O2"), profiles)


def config_id(config):
    cc, std, opt, profile = config
    return f"{cc[0]}{std[1:]}{opt[-1]}{profile[0]}"


def preflight(run):
    record = {"compilers": {}, "commands": [], "failures": []}
    for name in CC_NAMES:
        path = shutil.which(name)
        if path is None:
            fail(record, "preflight", name, "compiler on PATH", "missing")
            continue
        cc = Path(path).absolute()
        record["compilers"][name] = file_info(cc)
        code, version, stderr = command(record, [cc, "--version"], run)
        if code != 0 or not version or stderr:
            fail(record, "preflight", name, "version without warnings", code)
        identity = "!defined(__GNUC__) || defined(__clang__)" if name == "gcc" else "!defined(__clang__)"
        for standard, wrong_version in STANDARDS.items():
            probe = run / f"{name[0]}{standard[1:]}.c"
            probe.write_text(
                f"#if {identity}\n#error wrong C compiler\n#endif\n"
                f"#if {wrong_version}\n#error wrong C standard\n#endif\n"
                "#include <stdint.h>\n"
                "extern int32_t checked_shifts_probe(int32_t);\n"
                "int checked_shifts_probe(int x) { return x; }\n",
                encoding="ascii",
            )
            build_command(record, [cc, f"-std={standard}", "-O0", *WARNING_FLAGS, "-c", probe.name, "-o", probe.with_suffix(".o").name], run)
    write_json(run / "preflight.json", record)
    return record


def extract_guide():
    text = GUIDE.read_bytes().decode("utf-8")
    sections = re.split(r"(?m)^## ", text)
    matches = [section for section in sections if section.partition("\n")[0].rstrip("\r") == "検査付きシフト"]
    if len(matches) != 1 or text.count(ANCHOR) != 1:
        raise ValueError(f"expected one checked-shift section and anchor in {GUIDE}")
    section = matches[0]
    fence = re.search(r"(?m)^" + re.escape(ANCHOR) + r"\r?\n```cytlus\r?\n([\s\S]+?)^```[ \t]*\r?$", section)
    if fence is None or re.findall(r"(?m)^```[^\r\n]*", section) != ["```cytlus", "```"]:
        raise ValueError(f"expected one Cytlus block immediately after {ANCHOR}")
    return fence[1].encode("utf-8"), {"path": str(GUIDE), "anchor": ANCHOR, "line": text[:text.index(ANCHOR)].count("\n") + 1}


def stage_inputs(run, cases):
    source_dir = run / "src"
    source_dir.mkdir()
    names = {"cases.json"}
    for fixture in cases["inputs"].values():
        names.update([fixture["entry"], *fixture["support_files"]])
        if "link_driver" in fixture:
            names.add(fixture["link_driver"])
    for name in sorted(names):
        shutil.copyfile(FIXTURES / name, source_dir / name)
    example, origin = extract_guide()
    (source_dir / "guide.cyt").write_bytes(example)
    return source_dir, origin


def render_diagnostics(files, expected, operation):
    output = []
    for diagnostic in expected:
        path, line, column = (diagnostic[key] for key in ("file", "line", "column"))
        highlight = diagnostic["highlight"].replace("{op}", operation)
        message = diagnostic["message"].replace("{op}", operation)
        source_line = files[path].splitlines()[line - 1]
        if source_line[column - 1:column - 1 + len(highlight)] != highlight:
            raise ValueError(f"invalid diagnostic fixture: {path}:{line}:{column} {highlight!r}")
        pad = " " * len(str(line))
        underline = " " * column + "^" * len(highlight)
        output.append(
            f"error: {message}\n{pad}--> {path}:{line}:{column}\n"
            f"{pad} |\n{line} | {source_line}\n{pad} |{underline}\n\n"
        )
    if not output:
        raise ValueError("missing expected rejection diagnostic")
    return "".join(output).encode("utf-8")


def stage_diagnostics(run, cases):
    diagnostics = {}
    for direction, fixture in product(DIRECTIONS, cases["diagnostics"]):
        case_id = f"{direction}.{fixture['id']}"
        if case_id in diagnostics:
            raise ValueError(f"duplicate diagnostic: {case_id}")
        directory = run / "d" / str(len(diagnostics))
        directory.mkdir(parents=True)
        operation = f"checked_{direction}"
        files = {name: source.replace("{op}", operation) for name, source in fixture["files"].items()}
        for name, source in files.items():
            (directory / name).write_bytes(source.encode("utf-8"))
        diagnostics[case_id] = (directory, render_diagnostics(files, fixture["expected"], operation))
    return diagnostics


def check_diagnostics(run, compiler, profile, diagnostics):
    record = {"commands": [], "failures": [], "cases": {}}
    for case_id, (directory, expected) in diagnostics.items():
        code, stdout, stderr = command(record, [compiler, *PROFILES[profile], "main.cyt"], directory)
        entry = record["commands"][-1]
        entry["expected"] = {"exit": 1, "stdout": "", "stderr": expected.decode("utf-8")}
        record["cases"][case_id] = len(record["commands"]) - 1
        if (code, stdout, stderr) != (1, b"", expected):
            fail(record, "diagnostic", case_id, "fixed rejection diagnostic", "see command output")
    path = run / f"d{profile[0]}.json"
    write_json(path, record)
    return file_info(path) | {"count": len(record["cases"]), "failures": record["failures"]}


def c_tokens(source):
    return re.findall(r"\w+|>=|<=|==|<<|>>|\|\||[^\s]", source, re.ASCII)


def definitions(source):
    return {
        name: (signature, body, source.count("\n", 0, match.start()) + 1)
        for match in re.finditer(r"(?m)^([\w ]+? (\w+)\([^\n]*\)) \{\n([\s\S]*?)^\}", source)
        for signature, name, body in [match.groups()]
    }


def function_body(ty, direction, signature, body):
    width = int(ty[1:])
    signed = ty.startswith("i")
    unsigned_ty = f"u{width}"
    enum_type = signature.split()[1]
    amount_check = f"b < 0 || b >= {width}" if signed else f"b >= {width}"
    guard = (
        f"if ({amount_check}) {{ return ({enum_type})"
        "{ .cytlus_tag = UINT64_C(0), .cytlus_payload = { .cytlus_empty = 0 } }; }"
    )
    guard_tokens = c_tokens(guard)
    if c_tokens(body)[:len(guard_tokens)] != guard_tokens:
        return "amount guard and None return", guard

    prefix = ""
    if direction == "shl":
        result = f"({unsigned_ty})((0u + (u64)a) << b)"
        if signed:
            temporary = re.search(rf"(?m)^\s*{unsigned_ty}\s+(\w+)\s*=", body)
            if temporary is None:
                return "left shift and reduction", f"declaration initialized with {result}"
            bits = temporary[1]
            prefix = f"{unsigned_ty} {bits} = {result};"
            limit = f"({unsigned_ty})INT{width}_MAX"
            result = f"{bits} <= {limit} ? ({ty}){bits} : ({ty})({bits} - {limit} - 1) + INT{width}_MIN"
    else:
        result = f"({ty})((u64)a >> b)"
        if signed:
            result = f"a >= 0 ? {result} : -({ty})((u64)(-(a + 1)) >> b) - 1"
    some = (
        f"return ({enum_type})"
        "{ .cytlus_tag = UINT64_C(1), .cytlus_payload = "
        f"{{ .cytlus_variant_1 = {{ .cytlus_field_0 = {result} }} }} }};"
    )
    if c_tokens(body)[len(guard_tokens):] != c_tokens(prefix + some):
        return "shift and Some return", prefix + some
    return None


def range_reason(ty, direction):
    base = "The guard ensures 0 <= b < W <= 64. "
    if direction == "shl":
        reason = "0u forces unsigned arithmetic with at least 64 value bits; the unsigned cast retains W bits."
        if ty.startswith("i"):
            reason += " The low branch casts bits <= INTn_MAX. The high branch casts a difference in [0, INTn_MAX] then adds INTn_MIN."
        if ty == "i8":
            reason += " Input (1, 7) gives bits = 128, difference = 0, and Some(-128)."
        return base + reason
    reason = "The nonnegative operand stays nonnegative after promotion; the right shift cannot increase it."
    if ty.startswith("i"):
        reason += " For a < 0, -(a + 1) and the shifted quotient q are in [0, INTn_MAX]; -q - 1 is in [INTn_MIN, -1]."
    return base + reason


def check_shift_helpers(record, source, functions):
    results = {}
    lines = source.splitlines()
    for ty in TYPES:
        c_type = f"{'u' if ty.startswith('u') else ''}int{ty[1:]}_t"
        alias = f"typedef {c_type} {ty};"
        if lines.count(alias) != 1:
            fail(record, "structure", ty, alias, "missing fixed-width alias")
    for direction, ty in product(DIRECTIONS, TYPES):
        key = f"{direction}_{ty}"
        wrapper = f"shift_{key}"
        body = functions.get(wrapper, ("", "", None))[1]
        calls = re.findall(r"\breturn \w+ = (\w+)\(a, b\),", body)
        check = results[key] = {"wrapper": wrapper, "passed": False}
        if len(calls) != 1 or calls[0] not in functions:
            fail(record, "structure", wrapper, "one resolved checked-shift call", calls)
            continue
        name = calls[0]
        signature, body, line = functions[name]
        check.update(function=name, line=line)
        prototype = re.fullmatch(rf"static \w+ {name}\({ty} a, {ty} b\)", signature)
        if not prototype or lines.count(f"{signature};") != 1:
            fail(record, "structure", f"{name}:{line}", "matching static prototype and definition", signature)
            continue
        mismatch = function_body(ty, direction, signature, body)
        if mismatch:
            where, expected = mismatch
            fail(record, "structure", f"{name}:{line} {where}", expected, body)
            continue
        check.update(passed=True, c99_range=range_reason(ty, direction))
    return results


def trap_path(callee, marker):
    addition = (
        rf"tap\(3, \((?P<operand>\w+) = tap\({marker}, 1\), "
        rf"cytlus_checked_add_i32\((?P=operand), n\)\)\)"
    )
    if marker == 1:
        return rf"(?P<left>\w+) = {addition}, {callee}\((?P=left), tap\(2, 1\)\);"
    return rf"(?P<left>\w+) = tap\(1, 1\), {callee}\((?P=left), {addition}\);"


def propagation_path(callee, marker, argument, tag):
    error_return = (
        rf"(?P<value>\w+) = {argument}_argument\({marker}, n\);\s*"
        rf"if \((?P=value)\.cytlus_tag == UINT64_C\({tag}\)\) \{{\s*\{{"
        rf"[^{{;]*\{{[\s\S]*?return \w+;\s*\}}\s*\}}\s*"
    )
    tap = rf"tap\(\w+, (?P=value)\.cytlus_payload\.cytlus_variant_{1 - tag}\.cytlus_field_0\)"
    if marker == 1:
        success = rf"(?P<left>\w+) = {tap};\s*{callee}\((?P=left), tap\(2, 1\)\);"
    else:
        success = rf"{callee}\(\w+, {tap}\);"
    return error_return + success


def check_interruptions(record, functions, helpers):
    results = {}
    if any("function" not in helpers[f"{direction}_i32"] for direction in DIRECTIONS):
        return results
    names = {direction: helpers[f"{direction}_i32"]["function"] for direction in DIRECTIONS}
    for name, argument, tag in (("trap_argument", None, None), ("option_shift", "option", 0), ("result_shift", "result", 1)):
        _, body, line = functions.get(name, ("", "", None))
        results[name] = {"line": line, "paths": {}}
        for direction, marker in product(DIRECTIONS, (1, 2)):
            callee = names[direction]
            pattern = trap_path(callee, marker) if argument is None else propagation_path(callee, marker, argument, tag)
            matches = re.findall(pattern, body)
            passed = len(matches) == 1 and len(re.findall(rf"\b{callee}\s*\(", body)) == 2
            results[name]["paths"][f"{direction}.{marker}"] = passed
            if not passed:
                at = f"{name}:{line} {direction} argument {marker}"
                fail(record, "structure", at, "shift only after the argument succeeds", body)
    return results


def inspect_c(record, path, input_name, profile):
    source = path.read_text(encoding="utf-8")
    structural = {"artifact": file_info(path)}
    record["structure"][input_name] = structural
    if profile == "freestanding":
        includes = re.findall(r"(?m)^[ \t]*#[ \t]*include\b[^\r\n]*", source)
        structural["includes"] = includes
        for include in includes:
            if not re.fullmatch(r"[ \t]*#[ \t]*include[ \t]+<(?:stdint|stdbool)\.h>[ \t]*", include):
                fail(record, "freestanding_include", input_name, "stdint.h or stdbool.h", include)
    if input_name == "matrix":
        functions = definitions(source)
        helpers = check_shift_helpers(record, source, functions)
        structural["helpers"] = helpers
        structural["interruptions"] = check_interruptions(record, functions, helpers)
    else:
        symbols = sorted(set(re.findall(r"\b(?:cytlus_trap(?:_handler)?|abort)\b", source)))
        structural["trap_symbols"] = symbols
        if symbols:
            fail(record, "trap_leak", input_name, [], symbols)


def build_program(record, lane, source_dir, fixture, input_name, control, profile, compiler, cc, flags):
    stem = INPUT_STEMS[input_name]
    generated = lane / f"{stem}.c"
    if not build_command(record, [compiler, *PROFILES[profile], fixture["entry"]], source_dir, generated=generated):
        return None
    compiled = generated
    if input_name == "standalone" and control in ("trap_leak", "freestanding_include"):
        compiled = lane / f"{stem}x.c"
        if control == "trap_leak":
            data = generated.read_bytes() + f"\nvoid {TRAP_SYMBOL}(void) {{ }}\n".encode("ascii")
        else:
            data = EXTRA_INCLUDE.encode("ascii") + b"\n" + generated.read_bytes()
        compiled.write_bytes(data)
    inspect_c(record, compiled, input_name, profile)
    record["structure"][input_name]["original"] = file_info(generated)

    objects = [f"{stem}.o"]
    profile_flags = FREE_FLAGS if profile == "freestanding" else []
    if not build_command(record, [cc, *flags, *WARNING_FLAGS, *profile_flags, "-c", compiled.name, "-o", objects[0]], lane):
        return None
    if "link_driver" in fixture:
        driver = source_dir / fixture["link_driver"]
        objects.append("d.o")
        if not build_command(record, [cc, *flags, *WARNING_FLAGS, "-c", driver, "-o", "d.o"], lane):
            return None
    executable = lane / f"{stem}.exe"
    if not build_command(record, [cc, *flags, *objects, "-o", executable.name], lane):
        return None
    return executable


def output_lines(lines):
    return "".join(line + "\n" for line in lines)


def observe(record, lane, executable, case_id, args, code, lines, check):
    if executable is None:
        fail(record, "missing_observation", case_id, "built executable", None)
        return
    actual_exit, stdout, stderr = command(record, [executable, *args], lane)
    observed = record["commands"][-1]
    expected_stdout = output_lines(lines)
    observed["expected"] = {"exit": code, "stdout": expected_stdout, "stderr": ""}
    record["observations"][case_id] = len(record["commands"]) - 1
    if actual_exit is None or stderr:
        fail(record, "execution", case_id, "started, completed and empty stderr", observed)
        return
    if actual_exit != code:
        fail(record, check, f"{case_id}.exit", code, actual_exit)
    if stdout.replace(b"\r\n", b"\n") != expected_stdout.encode("utf-8"):
        fail(record, check, f"{case_id}.stdout", expected_stdout, observed["stdout"].replace("\r\n", "\n"))


def run_values(record, lane, executable, cases, control):
    for ty, direction in product(TYPES, DIRECTIONS):
        for fixture in cases["fixed_values"][ty]:
            case_id = f"{ty}.{direction}.{fixture['id']}"
            want = fixture[direction]
            lines = [want["tag"]]
            if want["tag"] == "some":
                lines.append(want["value"])
            if control == "value" and case_id in VALUE_CHANGES:
                lines = VALUE_CHANGES[case_id][0]
            observe(record, lane, executable, case_id, [f"{direction}_{ty}", fixture["a"], fixture["b"]], 0, lines, "value")


def run_config(run, config, compiler, guide, preflight, diagnostics, source_dir, cases, control):
    cc_name, std, opt, profile = config
    lane = run / config_id(config)
    lane.mkdir()
    c_compiler = preflight["compilers"].get(cc_name)
    record = {
        "config": {"cc": cc_name, "standard": std, "optimization": opt, "profile": profile},
        "compiler": compiler, "c_compiler": c_compiler, "guide": guide, "diagnostics": diagnostics[profile],
        "commands": [], "structure": {}, "observations": {}, "failures": [],
    }
    for issue in preflight["failures"] + diagnostics[profile]["failures"]:
        record["failures"].append(issue)
    if c_compiler is not None:
        flags = [f"-std={std}", opt]
        inputs = {"guide": {"entry": "guide.cyt"}, **cases["inputs"]}
        programs = {
            name: build_program(record, lane, source_dir, fixture, name, control, profile,
                                compiler["path"], c_compiler["path"], flags)
            for name, fixture in inputs.items()
        }
        observe(record, lane, programs["guide"], "guide", [], 43 if control == "guide" else 42, [], "guide")
        run_values(record, lane, programs["matrix"], cases, control)
        for fixture in cases["runs"]:
            case_id = fixture["id"]
            code = fixture["expected_exit"]
            if isinstance(code, dict):
                code = code[profile]
            trace = fixture["expected_stdout_lines"]
            if control == "order" and case_id == ORDER_CASE:
                trace = REVERSED_ORDER
            observe(record, lane, programs[fixture["input"]], case_id, fixture["args"], code, trace, "order")
    path = lane / "result.json"
    write_json(path, record)
    return {
        "record": str(path), "failures": record["failures"],
        "observations": len(record["observations"]),
        "helpers": sum(check.get("passed", False) for check in record["structure"].get("matrix", {}).get("helpers", {}).values()),
    }


def validate_case_inventory(cases):
    fixed = cases["fixed_values"]
    expected_cases = {f"{ty}.{direction}.{case['id']}" for ty in TYPES for direction in DIRECTIONS for case in fixed[ty]}
    runs = {case["id"] for case in cases["runs"]}
    if (
        set(fixed) != set(TYPES)
        or len(expected_cases) != 200
        or sum(len(values) for values in fixed.values()) * len(DIRECTIONS) != len(expected_cases)
        or len(runs) != len(cases["runs"]) or len(runs) != 22
        or len(cases["diagnostics"]) != 24
        or set(cases["inputs"]) != {"matrix", "standalone"}
    ):
        raise ValueError("missing, extra or duplicate checked-shift fixtures")
    return len(expected_cases) + len(runs) + 1


def run_suite(run, compiler, control):
    run.mkdir(exist_ok=True)
    cases = json.loads((FIXTURES / "cases.json").read_bytes())
    observation_count = validate_case_inventory(cases)
    source_dir, guide = stage_inputs(run, cases)
    preflight_record = preflight(run)
    inputs = {path.name: file_info(path)["sha256"] for path in sorted(source_dir.iterdir())}
    staged = stage_diagnostics(run, cases)
    diagnostics = {profile: check_diagnostics(run, compiler["path"], profile, staged)
                   for profile in dict.fromkeys(config[-1] for config in configs(control))}
    summary = {"control": control, "compiler": compiler, "inputs": inputs, "configs": {},
               "preflight": str(run / "preflight.json"), "diagnostics": diagnostics}
    for config in configs(control):
        name = config_id(config)
        result = run_config(run, config, compiler, guide, preflight_record, diagnostics, source_dir, cases, control)
        if result["observations"] != observation_count or result["helpers"] != len(DIRECTIONS) * len(TYPES):
            fail(result, "coverage", name, [observation_count, 16], [result["observations"], result["helpers"]])
        summary["configs"][name] = result
    write_json(run / "summary.json", summary)
    failed = [name for name, result in summary["configs"].items() if result["failures"]]
    print(f"{run}: {len(summary['configs'])} configurations, {len(failed)} failed", flush=True)
    if failed and control is None:
        for name in failed:
            print(f"  {name}: {summary['configs'][name]['failures'][0]}", file=sys.stderr)
    return summary


def expected_failures(control):
    record = {"failures": []}
    if control == "value":
        for case_id, (expected, actual) in VALUE_CHANGES.items():
            fail(record, "value", f"{case_id}.stdout", output_lines(expected), output_lines(actual))
    elif control == "trap_leak":
        fail(record, "trap_leak", "standalone", [], [TRAP_SYMBOL])
    elif control == "freestanding_include":
        fail(record, "freestanding_include", "standalone", "stdint.h or stdbool.h", EXTRA_INCLUDE)
    elif control == "guide":
        fail(record, "guide", "guide.exit", 43, 42)
    elif control == "order":
        fail(record, "order", f"{ORDER_CASE}.stdout", output_lines(REVERSED_ORDER), output_lines(ORDER_TRACE))
    return record["failures"]


def check_summary(record, name, suite, control, compiler, original_inputs):
    wanted = {config_id(config) for config in configs(control)}
    actual = suite["configs"]
    if wanted != actual.keys():
        fail(record, "coverage", name, sorted(wanted), sorted(actual))
    if suite["compiler"] != compiler or suite["inputs"] != original_inputs or suite["control"] != control:
        fail(record, "provenance", name, "original input and compiler hashes and selected control", suite["control"])
    for config, result in actual.items():
        if result["failures"] != expected_failures(control):
            fail(record, "unexpected_result", f"{name}/{config}", expected_failures(control), result["failures"])


def aggregate(run, compiler):
    record = {"commands": [], "failures": [], "controls": {}}
    normal = run_suite(run / "p", compiler, None)
    inputs = normal["inputs"]
    record["baseline"] = str(run / "p" / "summary.json")
    check_summary(record, "baseline", normal, None, compiler, inputs)
    if record["failures"]:
        write_json(run / "summary.json", record)
        return 1
    for control, short_dir in CONTROL_DIRS.items():
        directory = run / short_dir
        argv = [sys.executable, "-B", Path(__file__).resolve(), "--compiler", compiler["path"],
                "--logs", directory, "--negative-control", control]
        code, _, _ = command(record, argv, ROOT, timeout=900)
        summaries = list(directory.glob("*/summary.json"))
        evidence = record["controls"][control] = {"exit": code, "summaries": [str(path) for path in summaries]}
        if code != 1 or len(summaries) != 1:
            fail(record, "control_process", control, "exit 1 and one result summary", evidence)
            continue
        suite = json.loads(summaries[0].read_bytes())
        before = len(record["failures"])
        check_summary(record, control, suite, control, compiler, inputs)
        if len(record["failures"]) == before:
            evidence["detected"] = len(suite["configs"])
            print(f"  {control}: {evidence['detected']} detected", flush=True)
    restored = run_suite(run / "r", compiler, None)
    record["restored"] = str(run / "r" / "summary.json")
    check_summary(record, "restored", restored, None, compiler, inputs)
    write_json(run / "summary.json", record)
    return int(bool(record["failures"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", required=True, type=Path)
    parser.add_argument("--logs", type=Path, default=LOGS)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--negative-control", choices=CONTROL_DIRS)
    modes.add_argument("--check-negative-controls", action="store_true")
    args = parser.parse_args()
    args.logs.mkdir(parents=True, exist_ok=True)
    run = Path(mkdtemp(prefix="m", dir=args.logs.resolve()))
    try:
        compiler = file_info(args.compiler.absolute())
        write_json(run / "run.json", {"argv": sys.argv, "compiler": compiler, "python": sys.version})
        if args.check_negative_controls:
            return aggregate(run, compiler)
        suite = run_suite(run, compiler, args.negative_control)
        return int(any(result["failures"] for result in suite["configs"].values()))
    except (OSError, ValueError, KeyError, TypeError) as error:
        (run / "error.txt").write_text(str(error) + "\n", encoding="utf-8")
        print(f"{run}: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
