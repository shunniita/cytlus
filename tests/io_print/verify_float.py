#!/usr/bin/env python3
"""Public float output bytes, evaluation order and failures on the io-print matrix.

verify(directory, full) is the native suite entry point. Full reference data is
checked on both streams; every API/newline form also checks all fixed cases.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
from types import SimpleNamespace

sys.dont_write_bytecode = True
import float_reference as reference
import matrix
from verify_bytes import PRELUDE

ROOT = Path(__file__).resolve().parents[2]
INPUTS = 20160
FIXED_INPUTS = 160
CASES = 68
MODES = ("print", "println", "native", "lf", "crlf", "print-ref",
         "native-ref", "lf-ref", "crlf-ref")


def source():
    parts = [PRELUDE, 'extern "C" fn evaluated(event: i32);']
    parts.append("""fn line(kind: i32) -> io.Newline {
        evaluated(2);
        if kind == 3 || kind == 7 { return io.Newline::Lf(); }
        if kind == 4 || kind == 8 { return io.Newline::CrLf(); }
        return io.Newline::Native();
    }""")
    for width in (32, 64):
        parts.append(f"""fn next{width}(value: f{width}) -> f{width} {{
            evaluated(1);
            return value;
        }}""")
        for suffix, prefix in (("Out", ""), ("Err", "e")):
            p = "io." + prefix + "print"
            parts.append(f"""#[export] fn emit{width}{suffix}(value: f{width}, mode: i32) -> i32 {{
                if mode == 0 {{ return code({p}(next{width}(value))); }}
                if mode == 1 {{ return code({p}ln(next{width}(value))); }}
                if mode < 5 {{ return code({p}ln_with(next{width}(value), line(mode))); }}
                let v = next{width}(value);
                if mode == 5 {{ return code({p}_ref(&v)); }}
                return code({p}ln_ref(&v, line(mode)));
            }}""")
    return "\n".join(parts) + "\n"


def generate(directory, compiler):
    (directory / "float.cyt").write_bytes(source().encode("utf-8"))
    shutil.copyfile(Path(__file__).with_name("test_public_float.c"), directory / "driver.c")
    matrix.transpile(directory, compiler, "float.cyt")


def corpus():
    cases = [case for width in (32, 64) for case in reference.iter_cases(width)]
    fixed = [case for case in cases if not case["id"].startswith("random_")]
    if len(cases) != INPUTS or len(fixed) != FIXED_INPUTS:
        raise RuntimeError(f"reference corpus changed: {len(cases)} inputs, {len(fixed)} fixed")
    return cases, fixed


def payload(cases):
    return "".join(f'{c["width"]} {c["bits"]:x}\n' for c in cases).encode("ascii")


def newline(mode, windows):
    if mode in (0, 5):
        return b""
    if mode in (4, 8) or (windows and mode in (1, 2, 6)):
        return b"\r\n"
    return b"\n"


def expected(cases, mode, fault, windows):
    # A failed body write emits nothing. POSIX can emit the body before a failed
    # post-write flush; Windows fails its pre-write flush before emitting it.
    if fault == 1 or (fault == 2 and windows):
        return b""
    ending = newline(mode, windows) if fault == 0 else b""
    return b"".join(c["expected"].encode("ascii") + ending for c in cases)


def check_result(proc, wanted, label):
    actual = (proc.returncode, proc.stdout, proc.stderr)
    if actual != wanted:
        detail = []
        for name, got, want in zip(("stdout", "stderr"), actual[1:], wanted[1:]):
            if got != want:
                offset = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
                detail.append(f"{name}: bytes={len(got)}/{len(want)}, first mismatch={offset}, "
                              f"actual={got[offset:offset + 32]!r}, expected={want[offset:offset + 32]!r}")
        raise RuntimeError(f"{label}: exit={proc.returncode}/{wanted[0]}; " + "; ".join(detail))


def tests(cases, fixed):
    for stream in (0, 1):
        for mode, name in enumerate(MODES):
            yield stream, mode, 0, cases if mode == 0 else fixed, name
            for fault, label in ((1, "body-write"), (2, "body-flush"), (3, "newline-write")):
                if fault == 3 and mode in (0, 5):
                    continue
                yield stream, mode, fault, fixed, name + "-" + label


def check(exe, execute, cases, fixed):
    windows = os.name == "nt"
    count = 0
    for stream, mode, fault, inputs, name in tests(cases, fixed):
        label = f"{name}/stream={stream}/inputs={len(inputs)}"
        proc = execute([exe, str(stream), str(mode), str(fault), str(len(inputs))], input=payload(inputs),
                       cwd=Path(exe).parent, timeout=120, label=label)
        data = expected(inputs, mode, fault, windows)
        streams = (b"", data) if stream else (data, b"")
        # Driver checks every public Result; its exit code preserves the last
        # expected error after checking counters and evaluation for every input.
        status = 3 if fault == 2 else (2 if fault else 0)
        check_result(proc, (status, *streams), label)
        count += 1
    if count != CASES:
        raise RuntimeError(f"expected {CASES} checks, got {count}")


def verify(directory, full=True, compiler=None):
    compiler = Path(compiler) if compiler else matrix.run.build_cytlusc()
    cases, fixed = corpus()
    generate(directory, compiler)
    inputs = payload(cases)
    (directory / "inputs.txt").write_bytes(inputs)
    (directory / "reference.jsonl").write_text("".join(json.dumps(c, sort_keys=True) + "\n" for c in cases),
                                               encoding="utf-8", newline="\n")
    hashes = {name: hashlib.sha256((directory / name).read_bytes()).hexdigest()
              for name in ("float.cyt", "driver.c", "generated.c", "inputs.txt", "reference.jsonl")}
    hashes["compiler"] = hashlib.sha256(compiler.read_bytes()).hexdigest()
    (directory / "manifest.json").write_text(json.dumps(dict(inputs=INPUTS, fixed_inputs=FIXED_INPUTS,
        cases_per_configuration=CASES, seed=reference.SEED, hashes=hashes), indent=2), encoding="utf-8")
    return matrix.verify(directory, lambda exe, execute: check(exe, execute, cases, fixed), CASES, full)


def self_test():
    wanted = (0, b"-0.0\r\nNaN", b"")
    check_result(SimpleNamespace(returncode=0, stdout=wanted[1], stderr=b""), wanted, "positive")
    controls = ((0, b"-0.1\r\nNaN", b""), (0, b"-0.0\r\n", b""),
                (0, wanted[1] + b"\n", b""), (2, wanted[1], b""), (0, b"", wanted[1]))
    for index, (status, out, err) in enumerate(controls):
        try:
            check_result(SimpleNamespace(returncode=status, stdout=out, stderr=err), wanted, f"control-{index}")
        except RuntimeError:
            continue
        raise AssertionError(f"negative control {index} was accepted")
    valid = {"-".join(c): CASES for c in matrix.configurations()}
    for invalid in ({}, {**valid, next(iter(valid)): CASES - 1}):
        try:
            matrix.validate(invalid, CASES)
        except RuntimeError:
            continue
        raise AssertionError("incomplete matrix was accepted")
    cases, fixed = corpus()
    assert len(list(tests(cases, fixed))) == CASES
    print("PASS exact bytes, missing output, extra newline, status, stream and missing/count matrix controls")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--quick", action="store_true")
    mode.add_argument("--full", action="store_true")
    parser.add_argument("--log-dir", type=Path)
    parser.add_argument("--cytlusc", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return
    if args.log_dir is None:
        parser.error("--log-dir is required unless --self-test is selected")
    directory = args.log_dir.resolve()
    directory.mkdir(parents=True, exist_ok=True)
    if any(directory.iterdir()):
        raise ValueError(f"evidence directory must be empty: {directory}")
    temp_root = Path("C:/Users/Astromeda/AI-Temp/work" if os.name == "nt" else "/mnt/c/Users/Astromeda/AI-Temp/work")
    with tempfile.TemporaryDirectory(prefix="io-print-float41-", dir=temp_root) as tmp:
        for key in ("TEMP", "TMP", "TMPDIR"):
            os.environ[key] = tmp
        tempfile.tempdir = tmp
        verify(directory, args.full, args.cytlusc)


if __name__ == "__main__":
    main()
