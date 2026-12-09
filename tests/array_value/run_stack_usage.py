"""Measure shared array-value slots in actual Cytlus-generated C.

The run is evidence-producing: it saves both C inputs, every command stream,
raw ``-fstack-usage`` reports, slot/type metadata, and a summary under
``target/test-logs``.  A successful handwritten reference is never accepted
as evidence for the generated input; both inputs are compiled and executed in
every GCC/Clang, O0/O2 lane.
"""

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import time

from compiler_evidence import SUPPORT, record_compiler


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CYTLUS_SOURCE = HERE / "stack_slots.cyt"
REFERENCE_SOURCE = HERE / "stack_reference.c"
EXPECTED_EXIT = 21
TARGET_FUNCTIONS = ("call_result_slots", "array_literal_slots")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def function_body(source, name):
    match = re.search(r"\bi32\s+" + re.escape(name) + r"\s*\(void\)\s*\{", source)
    if match is None:
        raise ValueError("missing function definition: " + name)
    opening = source.find("{", match.start())
    depth = 0
    for index in range(opening, len(source)):
        if source[index] == "{":
            depth += 1
        elif source[index] == "}":
            depth -= 1
            if depth == 0:
                return source[opening + 1 : index]
    raise ValueError("unterminated function definition: " + name)


def parse_stack_usage(path):
    result = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        fields = line.split("\t")
        if len(fields) != 3:
            raise ValueError("malformed stack-usage line: " + line)
        location, byte_text, qualifier = fields
        name = location.rsplit(":", 1)[-1]
        if name in result:
            raise ValueError("duplicate stack-usage entry: " + name)
        result[name] = {"bytes": int(byte_text), "qualifier": qualifier, "raw": line}
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", help="optional unique log-directory suffix")
    args = parser.parse_args()
    run_id = args.run_id or datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    if not re.fullmatch(r"[A-Za-z0-9_-]+", run_id):
        parser.error("run-id must contain only letters, digits, underscore and hyphen")

    output = ROOT / "target" / "test-logs" / ("array-value-stack-" + run_id)
    output.mkdir(parents=True, exist_ok=False)
    generated_path = output / "generated.c"
    reference_path = output / "reference.c"
    reference_path.write_bytes(REFERENCE_SOURCE.read_bytes())

    tracked = [
        Path(__file__).resolve(), HERE / "compiler_evidence.py",
        SUPPORT / "cargo_artifact.py", CYTLUS_SOURCE, REFERENCE_SOURCE,
    ]
    hashes_before = {str(path.relative_to(ROOT)): digest(path) for path in tracked}
    checks = []
    executions = []

    def check(name, passed, **details):
        checks.append({"check": name, "passed": bool(passed), **details})

    def execute(command, name, cwd=ROOT, timeout=120):
        started = time.monotonic()
        record = {
            "name": name,
            "command": [str(item) for item in command],
            "cwd": str(cwd),
            "timeout_seconds": timeout,
        }
        try:
            result = subprocess.run(
                command, cwd=cwd, capture_output=True, timeout=timeout, check=False
            )
            stdout, stderr = result.stdout, result.stderr
            record.update(exit_code=result.returncode, timed_out=False)
        except subprocess.TimeoutExpired as error:
            stdout, stderr = error.stdout or b"", error.stderr or b""
            record.update(exit_code=None, timed_out=True)
        except OSError as error:
            stdout, stderr = b"", str(error).encode("utf-8")
            record.update(exit_code=None, timed_out=False, launch_error=str(error))
        record["seconds"] = round(time.monotonic() - started, 4)
        record["stdout"] = stdout.decode("utf-8", errors="replace")
        record["stderr"] = stderr.decode("utf-8", errors="replace")
        (output / (name + ".stdout.txt")).write_bytes(stdout)
        (output / (name + ".stderr.txt")).write_bytes(stderr)
        executions.append(record)
        return record, stdout

    build, _ = execute(
        ["cargo", "build", "--quiet", "--offline", "--message-format=json-render-diagnostics"],
        "cargo-build",
    )
    check("cargo-build", build.get("exit_code") == 0)
    cytlus_exe = record_compiler(build, checks, hashes_before)
    transpile, generated_bytes = None, b""
    if cytlus_exe:
        transpile, generated_bytes = execute([str(cytlus_exe), str(CYTLUS_SOURCE)], "transpile-generated-c")
    generated_path.write_bytes(generated_bytes)
    check(
        "actual-cytlus-transpile",
        transpile is not None and transpile.get("exit_code") == 0 and transpile.get("stderr") == "",
        generated_sha256=digest(generated_path),
    )

    generated = generated_path.read_text(encoding="utf-8")
    reference = reference_path.read_text(encoding="utf-8")
    try:
        generated_call = function_body(generated, "call_result_slots")
        generated_literal = function_body(generated, "array_literal_slots")
        reference_call = function_body(reference, "call_result_slots")
        reference_literal = function_body(reference, "array_literal_slots")
        bodies_available = True
    except ValueError as error:
        check("target-functions-present", False, error=str(error))
        bodies_available = False

    slot_metadata = {
        "call_result_slots": {
            "slot_count": 2,
            "c_type": "Payload",
            "reason": "two make_payload results occur in one full expression",
        },
        "array_literal_slots": {
            "slot_count": 1,
            "c_type": "cytlus_array_i32_64",
            "reason": "three separate assignment statements share one literal slot",
        },
    }
    if bodies_available:
        payload_slots = re.findall(r"^\s*Payload\s+(cytlus_temp\d+)\s*;", generated_call, re.M)
        check("generated:two-payload-slots", len(payload_slots) == 2, names=payload_slots)
        first_slots = []
        for variable, marker in (("first", 1), ("second", 2), ("third", 3)):
            match = re.search(
                r"const i32\s+" + variable + r"\s*=\s*\((cytlus_temp\d+)\s*=\s*"
                r"make_payload\(" + str(marker) + r"\),\s*\1\.marker\);",
                generated_call,
            )
            check("generated:separate-call:" + variable, match is not None)
            if match is not None:
                first_slots.append(match.group(1))
        check(
            "generated:separate-full-expressions-share",
            len(first_slots) == 3 and len(set(first_slots)) == 1,
            names=first_slots,
        )
        # Ordered arguments add an i32 value capture before the call. Keep that
        # cost in the reference too: the bound still measures only aggregate slots.
        simultaneous = re.search(
            r"const i32 simultaneous\s*=\s*\((cytlus_temp\d+)\s*=\s*"
            r"\((cytlus_temp\d+)\s*=\s*make_payload\(4\),\s*\2\.marker\),\s*"
            r"add\(\1,\s*\((cytlus_temp\d+)\s*=\s*"
            r"make_payload\(5\),\s*\3\.marker\)\)\);",
            generated_call,
        )
        simultaneous_names = list(simultaneous.groups()[1:]) if simultaneous else []
        argument_capture = simultaneous.group(1) if simultaneous else None
        check(
            "generated:scalar-argument-capture",
            argument_capture is not None
            and argument_capture not in payload_slots
            and re.search(
                r"^\s*i32\s+" + re.escape(argument_capture) + r"\s*;",
                generated_call,
                re.M,
            ) is not None,
            capture_name=argument_capture,
        )
        check(
            "reference:retains-scalar-argument-capture",
            re.search(r"^\s*i32 argument_value;", reference_call, re.M) is not None
            and re.search(
                r"const i32 simultaneous\s*=\s*\(argument_value\s*=\s*"
                r"make_payload\(4\)\.marker,\s*"
                r"add\(argument_value,\s*make_payload\(5\)\.marker\)\);",
                reference_call,
            ) is not None,
        )
        check(
            "generated:same-full-expression-distinct",
            simultaneous is not None
            and simultaneous_names[0] != simultaneous_names[1]
            and set(simultaneous_names) == set(payload_slots),
            names=simultaneous_names,
        )
        generated_return_sites = re.findall(r"make_payload\((\d+)\)", generated_call)
        check(
            "generated:five-aggregate-return-sites",
            generated_return_sites == ["1", "2", "3", "4", "5"],
            markers=generated_return_sites,
        )

        literal_slots = re.findall(
            r"^\s*cytlus_array_i32_64\s+(cytlus_temp\d+)\s*;", generated_literal, re.M
        )
        literal_name = literal_slots[0] if len(literal_slots) == 1 else None
        check("generated:one-literal-slot", len(literal_slots) == 1, names=literal_slots)
        literal_writes = (
            len(re.findall(r"\bvalues\s*=\s*" + re.escape(literal_name) + r"\s*;", generated_literal))
            if literal_name
            else 0
        )
        check("generated:three-literal-statements-share", literal_writes == 3, count=literal_writes)
        check(
            "generated:no-compound-literal-assignment",
            "(cytlus_array_i32_64)" not in generated_literal,
        )
        reference_return_sites = re.findall(r"make_payload\((\d+)\)", reference_call)
        check(
            "reference:same-return-sites",
            reference_return_sites == generated_return_sites
            and reference_return_sites == ["1", "2", "3", "4", "5"],
            generated_markers=generated_return_sites,
            reference_markers=reference_return_sites,
        )
        check(
            "reference:omits-measured-slots",
            re.search(r"^\s*Payload\s+cytlus_temp\d+\s*;", reference_call, re.M) is None
            and re.search(
                r"^\s*cytlus_array_i32_64\s+cytlus_temp\d+\s*;", reference_literal, re.M
            )
            is None,
        )
        check(
            "matching-aggregate-layout",
            "i32 cytlus_items[63]" in generated
            and "i32 cytlus_items[64]" in generated
            and "i32 cytlus_items[63]" in reference
            and "i32 cytlus_items[64]" in reference,
        )

    size_probes = {}
    for kind in ("generated", "reference"):
        size_probe = output / ("size_probe_" + kind + ".c")
        size_probe.write_text(
            '#include <stdio.h>\n#define main cytlus_' + kind + '_main\n#include "'
            + kind
            + '.c"\n#undef main\nint main(void) { '
            'printf("Payload=%zu\\ncytlus_array_i32_64=%zu\\n", '
            'sizeof(Payload), sizeof(cytlus_array_i32_64)); return 0; }\n',
            encoding="utf-8",
            newline="",
        )
        size_probes[kind] = size_probe

    compilers = []
    for requested in ("gcc", "clang"):
        executable = shutil.which(requested)
        check(requested + ":available", executable is not None)
        if executable is None:
            continue
        version, _ = execute([executable, "--version"], requested + "-version", timeout=10)
        compilers.append(
            {
                "name": requested,
                "executable": executable,
                "version": version.get("stdout", "").splitlines()[0]
                if version.get("stdout")
                else "",
            }
        )
    check("two-required-compilers", len(compilers) == 2, found=[item["name"] for item in compilers])

    type_sizes = {}
    type_size_sources = {}
    stack_qualifiers = []
    measurements = []
    for compiler in compilers:
        compiler_name = compiler["name"]
        compiler_size_sources = {}
        for kind, size_probe in size_probes.items():
            size_exe = output / (
                "size-" + compiler_name + "-" + kind + (".exe" if os.name == "nt" else "")
            )
            size_compile, _ = execute(
                [
                    compiler["executable"],
                    "-std=c99",
                    "-O0",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    str(size_probe),
                    "-o",
                    str(size_exe),
                ],
                compiler_name + "-size-" + kind + "-compile",
            )
            size_run, size_stdout = execute(
                [str(size_exe)], compiler_name + "-size-" + kind + "-run", timeout=10
            )
            parsed_sizes = {
                name: int(value)
                for name, value in re.findall(
                    rb"^(Payload|cytlus_array_i32_64)=(\d+)\r?$", size_stdout, re.M
                )
            }
            # Byte regex keys arrive as bytes; normalize for JSON and lookup.
            parsed_sizes = {
                (name.decode("ascii") if isinstance(name, bytes) else name): value
                for name, value in parsed_sizes.items()
            }
            size_ok = (
                size_compile.get("exit_code") == 0
                and size_run.get("exit_code") == 0
                and set(parsed_sizes) == {"Payload", "cytlus_array_i32_64"}
            )
            check(
                compiler_name + ":type-sizes:" + kind,
                size_ok,
                input_c=str((output / (kind + ".c"))),
                sizes=parsed_sizes,
            )
            compiler_size_sources[kind] = parsed_sizes
        sizes_match = (
            set(compiler_size_sources) == {"generated", "reference"}
            and compiler_size_sources["generated"] == compiler_size_sources["reference"]
            and set(compiler_size_sources["generated"])
            == {"Payload", "cytlus_array_i32_64"}
        )
        check(
            compiler_name + ":generated-reference-type-sizes-match",
            sizes_match,
            generated=compiler_size_sources.get("generated", {}),
            reference=compiler_size_sources.get("reference", {}),
        )
        type_size_sources[compiler_name] = compiler_size_sources
        type_sizes[compiler_name] = compiler_size_sources.get("generated", {})

        for optimization in ("O0", "O2"):
            lane_reports = {}
            lane_qualifiers_fixed = {}
            for kind, source in (("generated", generated_path), ("reference", reference_path)):
                lane = compiler_name + "-" + optimization + "-" + kind
                object_path = output / (lane + ".o")
                report_path = object_path.with_suffix(".su")
                compile_record, _ = execute(
                    [
                        compiler["executable"],
                        "-std=c99",
                        "-" + optimization,
                        "-fstack-usage",
                        "-fno-lto",
                        "-Wall",
                        "-Wextra",
                        "-Werror=implicit-function-declaration",
                        "-Werror=parentheses",
                        "-c",
                        str(source),
                        "-o",
                        str(object_path),
                    ],
                    lane + "-compile",
                )
                compile_ok = compile_record.get("exit_code") == 0 and report_path.is_file()
                check(lane + ":compile-and-report", compile_ok, report=str(report_path))
                if compile_ok:
                    try:
                        parsed = parse_stack_usage(report_path)
                        functions_ok = all(name in parsed for name in TARGET_FUNCTIONS)
                        check(lane + ":target-stack-entries", functions_ok)
                        if functions_ok:
                            lane_reports[kind] = parsed
                            qualifiers = {
                                name: parsed[name]["qualifier"] for name in TARGET_FUNCTIONS
                            }
                            qualifiers_fixed = all(
                                qualifier == "static" for qualifier in qualifiers.values()
                            )
                            lane_qualifiers_fixed[kind] = qualifiers_fixed
                            stack_qualifiers.append(
                                {
                                    "compiler": compiler_name,
                                    "optimization": optimization,
                                    "input": kind,
                                    "qualifiers": qualifiers,
                                    "passed": qualifiers_fixed,
                                }
                            )
                            check(
                                lane + ":target-stack-qualifiers-static",
                                qualifiers_fixed,
                                expected="static",
                                actual=qualifiers,
                            )
                    except (ValueError, OSError) as error:
                        check(lane + ":parse-stack-report", False, error=str(error))

                executable_path = output / (lane + (".exe" if os.name == "nt" else ""))
                link_record, _ = execute(
                    [compiler["executable"], str(object_path), "-o", str(executable_path)],
                    lane + "-link",
                )
                run_record, _ = execute([str(executable_path)], lane + "-run", timeout=10)
                check(
                    lane + ":actual-execution",
                    link_record.get("exit_code") == 0
                    and not run_record.get("timed_out", False)
                    and run_record.get("exit_code") == EXPECTED_EXIT,
                    expected_exit=EXPECTED_EXIT,
                    actual_exit=run_record.get("exit_code"),
                )

            for function in TARGET_FUNCTIONS:
                metadata = slot_metadata[function]
                sizes = type_sizes.get(compiler_name, {})
                have_data = (
                    "generated" in lane_reports
                    and "reference" in lane_reports
                    and function in lane_reports["generated"]
                    and function in lane_reports["reference"]
                    and metadata["c_type"] in sizes
                    and sizes_match
                    and lane_qualifiers_fixed.get("generated", False)
                    and lane_qualifiers_fixed.get("reference", False)
                )
                if have_data:
                    generated_bytes = lane_reports["generated"][function]["bytes"]
                    reference_bytes = lane_reports["reference"][function]["bytes"]
                    slot_bytes = metadata["slot_count"] * sizes[metadata["c_type"]]
                    bound = reference_bytes + slot_bytes
                    passed = generated_bytes <= bound
                    measurement = {
                        "compiler": compiler_name,
                        "optimization": optimization,
                        "function": function,
                        "generated_bytes": generated_bytes,
                        "reference_bytes": reference_bytes,
                        "slot_count": metadata["slot_count"],
                        "slot_type": metadata["c_type"],
                        "slot_type_size": sizes[metadata["c_type"]],
                        "allowed_slot_bytes": slot_bytes,
                        "bound_bytes": bound,
                        "generated_qualifier": lane_reports["generated"][function][
                            "qualifier"
                        ],
                        "reference_qualifier": lane_reports["reference"][function][
                            "qualifier"
                        ],
                        "passed": passed,
                    }
                    measurements.append(measurement)
                    check(
                        compiler_name + "-" + optimization + ":bound:" + function,
                        passed,
                        **{key: value for key, value in measurement.items() if key != "passed"},
                    )
                else:
                    check(
                        compiler_name + "-" + optimization + ":bound:" + function,
                        False,
                        reason="missing compiler size or stack report",
                    )

    expected_measurements = 2 * 2 * len(TARGET_FUNCTIONS)
    check(
        "all-eight-resource-comparisons",
        len(measurements) == expected_measurements,
        actual=len(measurements),
        expected=expected_measurements,
    )
    hashes_after = {key: digest(ROOT / key) for key in hashes_before}
    check("inputs-stable-during-run", hashes_before == hashes_after)

    summary = {
        "scope": "actual Cytlus-generated C shared slots and stack usage",
        "created_utc": datetime.now(timezone.utc).isoformat(),
        "platform": platform.platform(),
        "python": sys.version,
        "cwd": str(ROOT),
        "cytlus_source": str(CYTLUS_SOURCE.relative_to(ROOT)),
        "generated_c": str(generated_path),
        "reference_c": str(reference_path),
        "generated_c_sha256": digest(generated_path),
        "reference_c_sha256": digest(reference_path),
        "compilers": compilers,
        "compiler_conditions": ["-std=c99", "-O0/-O2", "-fstack-usage", "-fno-lto"],
        "slot_metadata": slot_metadata,
        "type_sizes_by_compiler": type_sizes,
        "type_size_sources_by_compiler": type_size_sources,
        "stack_qualifiers": stack_qualifiers,
        "measurements": measurements,
        "sha256_before": hashes_before,
        "sha256_after": hashes_after,
        "checks": checks,
        "executions": executions,
        "passed": sum(item["passed"] for item in checks),
        "total": len(checks),
    }
    summary_path = output / "summary.json"
    summary_path.write_text(
        json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )

    report = [
        "# Array value generated-C stack report",
        "",
        "This run measures the actual output of `cytlusc`; the handwritten C is only the no-slot reference.",
        "",
        "## Compiler-observed type sizes",
        "",
        "| Compiler | Type | Generated C | Reference C | Match |",
        "|---|---|---:|---:|---|",
    ]
    for compiler in compilers:
        compiler_name = compiler["name"]
        sources = type_size_sources.get(compiler_name, {})
        generated_sizes = sources.get("generated", {})
        reference_sizes = sources.get("reference", {})
        for c_type in ("Payload", "cytlus_array_i32_64"):
            generated_size = generated_sizes.get(c_type)
            reference_size = reference_sizes.get(c_type)
            report.append(
                "| {} | `{}` | {} | {} | {} |".format(
                    compiler_name,
                    c_type,
                    generated_size if generated_size is not None else "missing",
                    reference_size if reference_size is not None else "missing",
                    "PASS"
                    if generated_size is not None and generated_size == reference_size
                    else "FAIL",
                )
            )
    report.extend(
        [
            "",
            "## Stack usage",
            "",
        "| Compiler | Opt | Function | Generated | Reference | Slots | Type size | Bound | Qualifier | Result |",
        "|---|---:|---|---:|---:|---:|---:|---:|---|---|",
        ]
    )
    for item in measurements:
        report.append(
            "| {compiler} | {optimization} | `{function}` | {generated_bytes} | "
            "{reference_bytes} | {slot_count} | {slot_type_size} | {bound_bytes} | "
            "{generated_qualifier}/{reference_qualifier} | {result} |".format(
                result="PASS" if item["passed"] else "FAIL", **item
            )
        )
    report.extend(
        [
            "",
            "Generated C: `generated.c`",
            "",
            "Direct-access reference C: `reference.c`",
            "",
            "Raw compiler reports are the `*.su` files in this directory. Commands, versions, hashes, exits, and streams are in `summary.json`.",
            "",
            "Checks: {}/{} passed.".format(summary["passed"], summary["total"]),
        ]
    )
    (output / "report.md").write_text("\n".join(report) + "\n", encoding="utf-8")

    print("{}/{} passed".format(summary["passed"], summary["total"]))
    print(summary_path)
    return 0 if summary["passed"] == summary["total"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
