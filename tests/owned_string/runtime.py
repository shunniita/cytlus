#!/usr/bin/env python3
"""Compile and execute the shared pre-publication fixtures with fixed oracles."""

import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

FIXTURES = Path(__file__).with_name("runtime")
EXPECTED_SHA256 = "803f235103ed842666b4f981fb88646e1519e916860ddd0c920210db4154aff9"
PROFILES = ("hosted", "freestanding")
SUITE_PINS = {
    "contracts": "9f0d10abd433b0000100354e0ff12d17a055498f4f3553d9302516cd469a083e",
    "protection": "0e21542991ea87f0c301292e1e08c2acbc82ed44043374505126a559511828d0",
    "foreach": "10add6e0dc9f148c4b708077d15757d6685ace973940dfd3eb99d004f3580211",
    "comparison": "b4c8c08d9dddfcec5297d06715b2d8ba7e1d27f17699d2980fbaa5c7c5301399",
    "substring": "81d0c2e240796ba49f4014b758d668d0cc6460d5decea4ab07942d5702775e2e",
    "bytes": "bc9e5257ae685ca791800b69b232d431c2a5b206c46512ba8dd469b049bbb6b4",
    "index": "4ff9eb680d08935215438e536963c4877eed07b16fd411619daa46d87c8f5f0a",
    "view": "89db16c05ed360d0161da72be7a9269469db0db8cf974fdc3700612483d5fa8f",
    "access": "d125d793280530d907d0ed4b0da17bc20c734a502e2be4ceb0b5f64b4617bf33",
    "ownership": "f35d1566fd897f3fd5c034c32840d4a99ef19e6405f2bc0d1b2b40c8b44a9c11",
    "runtime": EXPECTED_SHA256,
    "append": "d7b7b460792716c6e10d9718730a428196b121554e1eb8c9367b7826a4345e2a",
    "lifecycle": "04a4f896e11b9e78a0b763269a536c05d5f0df3611e6992fba786d5c6ea39d50",
    "reserve": "e6c9b50b733ac5ef9f218e02a57b76eb3ed486efcf6c4a95b97a84abb081f1ca",
}


def save_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def expectations(path, suite="runtime"):
    raw = path.read_bytes().replace(b"\r\n", b"\n")
    if hashlib.sha256(raw).hexdigest() != SUITE_PINS[suite]:
        raise ValueError("fixed expectations changed")
    return json.loads(raw)


def execute(command, directory, timeout):
    """Keep partial output and make startup failures and timeouts distinct."""
    directory.mkdir(parents=True)
    row = {"command": [str(part) for part in command], "timeout_seconds": timeout,
           "exit": None, "timed_out": False, "error": ""}
    with (directory / "stdout").open("wb") as out, (directory / "stderr").open("wb") as err:
        try:
            child = subprocess.run(command, stdout=out, stderr=err, cwd=directory, timeout=timeout)
            row["exit"] = child.returncode
        except subprocess.TimeoutExpired:
            row["timed_out"] = True
        except OSError as error:
            row["error"] = str(error)
    for stream in ("stdout", "stderr"):
        row[stream] = (directory / stream).read_bytes().hex()
    save_json(directory / "result.json", row)
    return row


def matches(row, expected):
    return (not row["timed_out"] and not row["error"]
            and row["exit"] == expected["exit"]
            and all(row[stream] == expected[stream].encode().hex() for stream in ("stdout", "stderr")))


def validate(rows, configurations, expected):
    keys = {(configuration, profile, case) for configuration in configurations
            for case, profiles in expected.items() for profile in profiles}
    observed = [(row["configuration"], row["profile"], row["case"]) for row in rows]
    if len(observed) != len(keys) or set(observed) != keys:
        raise ValueError("missing, extra, or duplicate execution")
    bad = [row for row in rows if not matches(row, expected[row["case"]][row["profile"]])]
    if bad:
        raise ValueError("unexpected execution: " + ", ".join("/".join(
            (row["configuration"], row["profile"], row["case"])) for row in bad))


def negative_processes(output, expected):
    controls = []
    for name, program, timeout in (
            ("normal-exit", "raise SystemExit(0)", 5),
            ("arbitrary-failure", "raise SystemExit(2)", 5),
            ("abort-code-without-marker", "raise SystemExit(98)", 5),
            ("timeout", "import time; time.sleep(60)", 0.2)):
        row = execute([sys.executable, "-c", program], output / name, timeout)
        valid = (row["timed_out"] and row["exit"] is None and not row["error"]) if name == "timeout" else (
            not row["timed_out"] and not row["error"] and row["exit"] == {
                "normal-exit": 0, "arbitrary-failure": 2, "abort-code-without-marker": 98}[name])
        controls.append({"control": name, "valid_control": valid,
                         "detected": valid and not matches(row, expected["bounds"]["hosted"])})
    missing = execute([str(output / "does-not-exist")], output / "start-error", 5)
    valid = bool(missing["error"]) and not missing["timed_out"] and missing["exit"] is None
    controls.append({"control": "start-error", "valid_control": valid,
                     "detected": valid and not matches(missing, expected["bounds"]["hosted"])})
    return controls


def rejects(action):
    try:
        action()
    except ValueError:
        return True
    return False


def negative_records(output, rows, configurations, expected, fixtures=FIXTURES):
    controls = []
    for name, changed in (("missing", rows[1:]), ("extra", rows + rows[:1]),
                          ("missing-case", [row for row in rows if row["case"] != "bounds"]),
                          ("missing-profile", [row for row in rows if row["profile"] != "hosted"])):
        detected = rejects(lambda: validate(changed, configurations, expected))
        save_json(output / f"{name}.json", {"observations": changed, "detected": detected})
        controls.append({"control": name, "detected": detected})
    for stream in ("exit", "stdout", "stderr"):
        changed = copy.deepcopy(expected)
        changed["normal"]["hosted"][stream] = 8 if stream == "exit" else changed["normal"]["hosted"][stream] + "x"
        detected = rejects(lambda: validate(rows, configurations, changed))
        save_json(output / f"expected-{stream}.json", {"expectations": changed, "detected": detected})
        controls.append({"control": f"expected-{stream}", "detected": detected})
    altered = output / "altered-expectations.json"
    altered.write_bytes((fixtures / "expectations.json").read_bytes() + b" ")
    controls.append({"control": "expectation-pin", "detected": rejects(lambda: expectations(altered, fixtures.name))})
    return controls


def compiler_command(configuration, profile, source, driver, executable):
    arguments = configuration.split()
    if arguments[0] == "cl":
        flags = ["/nologo", "/utf-8", "/W3", "/WX", "/wd4101", "/D_CRT_SECURE_NO_WARNINGS",
                 f"/DCYTLUS_TEST_HOSTED={int(profile == 'hosted')}"]
        if profile == "freestanding":
            flags.append("/GS-")
        return [*arguments, *flags, str(source), str(driver), f"/Fe{executable}"]
    flags = ["-pedantic-errors", "-Wall", "-Wextra", "-Werror",
             f"-DCYTLUS_TEST_HOSTED={int(profile == 'hosted')}"]
    if profile == "freestanding":
        flags.append("-ffreestanding")
    return [*arguments, *flags, str(source), str(driver), "-o", str(executable)]


def run_matrix(generated, output, configurations, expected):
    rows, builds = [], []
    for number, configuration in enumerate(configurations):
        slug = re.sub(r"[^a-zA-Z0-9]+", "-", configuration).strip("-")
        for profile in PROFILES:
            directory = output / f"{number}-{slug}" / profile
            directory.mkdir(parents=True)
            source = directory / "generated.c"
            content = (generated / f"{profile}.c").read_bytes()
            for extra, before in (("preamble.c", True), ("instrumentation.c", False)):
                path = generated / extra
                if path.exists():
                    content = path.read_bytes() + content if before else content + path.read_bytes()
            source.write_bytes(content)
            driver = directory / "driver.c"
            shutil.copyfile(generated / "driver.c", driver)
            executable = directory / "program.exe"
            build = execute(compiler_command(configuration, profile, source, driver, executable),
                            directory / "build", 120)
            builds.append({"configuration": configuration, "profile": profile, **build})
            if build["exit"] != 0 or build["error"] or build["timed_out"]:
                continue
            for case in expected:
                if profile not in expected[case]:
                    continue
                row = execute([str(executable), case], directory / case, 10)
                rows.append({"configuration": configuration, "profile": profile, "case": case, **row})
    save_json(output / "builds.json", builds)
    save_json(output / "observations.json", rows)
    validate(rows, configurations, expected)
    return rows


def generate_cli(compiler, output):
    generated = output / "cli-input"
    generated.mkdir()
    for name in ("entry.cyt", "declarations.cyt", "driver.c", "expectations.json"):
        shutil.copyfile(FIXTURES / name, generated / name)
    for profile in PROFILES:
        command = [str(compiler.resolve())]
        if profile == "freestanding":
            command.append("--freestanding")
        command.append(str(generated / "entry.cyt"))
        result = execute(command, output / f"cli-{profile}", 120)
        if result["exit"] != 0 or result["error"] or result["timed_out"]:
            raise ValueError(f"CLI compilation failed: {profile}")
        (generated / f"{profile}.c").write_bytes(bytes.fromhex(result["stdout"]))
    return generated


def input_directory(args, output, expected):
    if args.compiler and args.suite != "runtime":
        raise ValueError(f"{args.suite} requires test-only observations inside bundled string; use --generated")
    if args.compiler:
        generated = generate_cli(args.compiler, output)
    elif args.generated:
        generated = args.generated.resolve()
    else:
        raise ValueError("--generated or --compiler is required")
    if expectations(generated / "expectations.json", args.suite) != expected:
        raise ValueError("copied expectations differ")
    return generated


def compiler_configurations(requested):
    if requested:
        configurations = requested
    elif "CYTLUS_ALLOCATOR_CC" in os.environ:
        configurations = [os.environ["CYTLUS_ALLOCATOR_CC"]]
    else:
        configurations = [f"{cc} -std=c99 {opt}" for cc in ("gcc", "clang")
                          if shutil.which(cc) for opt in ("-O0", "-O2")]
    if not configurations or len(set(configurations)) != len(configurations):
        raise ValueError("a nonempty list of unique compiler configurations is required")
    if any(not configuration.split() for configuration in configurations):
        raise ValueError("an empty compiler configuration is invalid")
    return configurations


def run_suite(args, output, summary):
    fixtures = FIXTURES.with_name(args.suite)
    expected = expectations(fixtures / "expectations.json", args.suite)
    controls = summary["controls"]
    if args.self_test or args.self_test_only:
        controls.extend(negative_processes(output / "controls", expected))
    if not args.self_test_only:
        generated = input_directory(args, output, expected)
        configurations = compiler_configurations(args.cc)
        summary["configurations"] = configurations
        rows = run_matrix(generated, output, configurations, expected)
        summary["executions"] = len(rows)
        if args.self_test:
            controls.extend(negative_records(output, rows, configurations, expected, fixtures))
    missed = [row["control"] for row in controls if not row["detected"]]
    if missed:
        raise ValueError("negative controls were accepted: " + ", ".join(missed))


def options():
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group()
    inputs.add_argument("--compiler", type=Path, help="published cytlusc; compile the same entry.cyt through the CLI")
    inputs.add_argument("--generated", type=Path, help="directory with hosted.c, freestanding.c and shared fixtures")
    parser.add_argument("--suite", choices=tuple(SUITE_PINS), default=FIXTURES.name,
                        help="lifecycle, reserve, append and ownership need internal test observations and accept only --generated")
    parser.add_argument("--output", required=True, type=Path, help="new output directory")
    parser.add_argument("--cc", action="append", help="compiler configuration; repeat for a matrix")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--self-test-only", action="store_true")
    return parser.parse_args()


def main():
    args = options()
    output = args.output.resolve()
    output.mkdir(parents=True)
    summary = {"suite": args.suite, "passed": False, "configurations": [], "executions": 0, "controls": []}
    try:
        run_suite(args, output, summary)
        summary["passed"] = True
    except (ValueError, OSError) as error:
        summary["error"] = str(error)
    save_json(output / "summary.json", summary)
    print(json.dumps(summary, indent=2))
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
