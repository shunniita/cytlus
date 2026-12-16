#!/usr/bin/env python3
"""Check public float output under a verified comma numeric locale.

Standalone for task 4.2; verify(directory, full) is available for later suite
registration. Linux --generate-locale uses localedef and process-local LOCPATH,
without installing or changing a system locale. Missing locale is never skipped.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

sys.dont_write_bytecode = True
import matrix
import verify_float as public
from verify_runtime import windows_env

CASES = 4
MISSING_LOCALE = "cytlus_missing_locale_42"


def locale_environment(directory, generate_locale):
    env = windows_env() if os.name == "nt" else os.environ.copy()
    if generate_locale:
        if os.name == "nt":
            raise ValueError("localedef is only supported on Linux")
        evidence = matrix.Evidence(directory / "locale-generation")
        output = evidence.directory / "locales"
        output.mkdir()
        command = ["localedef", "--no-archive", "-i", "de_DE", "-f", "UTF-8",
                   str(output / "de_DE.UTF-8")]
        proc = evidence.execute(command, timeout=120, label="process-local de_DE.UTF-8 generation")
        proc.check_returncode()
        env["LOCPATH"] = str(output)
    return env


def check(exe, execute, fixed, env, locale):
    base = [exe, "probe", "0", "0", str(len(fixed)), locale]
    proc = execute(base, env=env, timeout=120, label="verify actual comma locale")
    public.check_result(proc, (0, b"decimal_point=,", b""), "comma locale probe")
    for stream in (0, 1):
        command = [exe, str(stream), "0", "0", str(len(fixed)), locale]
        proc = execute(command, input=public.payload(fixed), env=env, timeout=120,
                       label=f"comma locale/f32+f64/stream={stream}/inputs={len(fixed)}")
        data = public.expected(fixed, 0, 0, os.name == "nt")
        streams = (b"", data) if stream else (data, b"")
        public.check_result(proc, (0, *streams), f"comma locale/stream={stream}")
    base[-1] = MISSING_LOCALE
    proc = execute(base, env=env, timeout=120, label="missing locale must fail before output")
    public.check_result(proc, (96, b"", b""), "missing locale negative control")


def verify(directory, full=True, compiler=None, generate_locale=False):
    compiler = Path(compiler) if compiler else matrix.run.build_cytlusc()
    _, fixed = public.corpus()
    public.generate(directory, compiler)
    shutil.copyfile(Path(__file__).with_name("test_public_float.c"), directory / "test_public_float.c")
    shutil.copyfile(Path(__file__).with_name("test_float_locale.c"), directory / "driver.c")
    (directory / "inputs.txt").write_bytes(public.payload(fixed))
    (directory / "reference.jsonl").write_text(
        "".join(json.dumps(case, sort_keys=True) + "\n" for case in fixed), encoding="utf-8", newline="\n")
    env = locale_environment(directory, generate_locale)
    locale = "German" if os.name == "nt" else "de_DE.UTF-8"
    files = ("float.cyt", "generated.c", "driver.c", "test_public_float.c", "inputs.txt", "reference.jsonl")
    hashes = {name: hashlib.sha256((directory / name).read_bytes()).hexdigest() for name in files}
    hashes["compiler"] = hashlib.sha256(compiler.read_bytes()).hexdigest()
    manifest = dict(fixed_inputs=len(fixed), widths=[32, 64], streams=["stdout", "stderr"],
                    cases_per_configuration=CASES, locale=locale, missing_locale=MISSING_LOCALE,
                    generated_locale=generate_locale, LOCPATH=env.get("LOCPATH"), hashes=hashes)
    (directory / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    return matrix.verify(directory, lambda exe, execute: check(exe, execute, fixed, env, locale), CASES, full)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--quick", action="store_true")
    mode.add_argument("--full", action="store_true")
    parser.add_argument("--log-dir", type=Path, required=True)
    parser.add_argument("--cytlusc", type=Path)
    parser.add_argument("--generate-locale", action="store_true")
    args = parser.parse_args()
    directory = args.log_dir.resolve()
    directory.mkdir(parents=True, exist_ok=True)
    if any(directory.iterdir()):
        raise ValueError(f"evidence directory must be empty: {directory}")
    temp_root = Path("C:/Users/Astromeda/AI-Temp/work" if os.name == "nt" else "/mnt/c/Users/Astromeda/AI-Temp/work")
    with tempfile.TemporaryDirectory(prefix="io-print-float42-", dir=temp_root) as tmp:
        for key in ("TEMP", "TMP", "TMPDIR"):
            os.environ[key] = tmp
        tempfile.tempdir = tmp
        verify(directory, args.full, args.cytlusc, args.generate_locale)


if __name__ == "__main__":
    main()
