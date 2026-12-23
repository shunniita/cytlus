"""Exercise generated string operations and a failing sanitizer control."""
import argparse
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
CASES = ("97_str_bounds", "98_str_slice_trap", "99_str_index_trap", "100_str_byte_trap")


def run_case(args, name, source, free, control=None):
    path = args.scratch / name
    path.mkdir()
    c_file = path / "program.c"
    c_file.write_text(source, encoding="utf-8")
    exe = path / ("program.exe" if os.name == "nt" else "program")
    flags = ["-std=c11", "-O0", "-fno-omit-frame-pointer",
             f"-fsanitize={args.sanitize}", "-fno-sanitize-recover=all"]
    objects = [c_file]
    if free:
        obj = path / "program.o"
        subprocess.run([args.cc, *flags, "-ffreestanding", "-fno-builtin",
                        "-c", c_file, "-o", obj], check=True)
        objects = [obj, ROOT / "tests/freestanding/handler.c"]
    subprocess.run([args.cc, *flags, *objects, "-o", exe], check=True)
    env = os.environ.copy()
    if control:
        # A Windows symbolizer may stall on the intentional fault. Keep the report.
        for key in ("ASAN_OPTIONS", "UBSAN_OPTIONS"):
            env[key] = "symbolize=0:abort_on_error=0"
    result = subprocess.run([exe], cwd=path, env=env, capture_output=True, timeout=15)
    (path / "stdout").write_bytes(result.stdout)
    (path / "stderr").write_bytes(result.stderr)
    print(name, "exit", result.returncode, flush=True)
    if control:
        if result.returncode == 0 or not all(text in result.stderr for text in control):
            raise RuntimeError(f"{name}: missing {control!r}: {result.stderr!r}")
        return
    trap = free and not name.startswith("97_")
    expected = (42, b"CYTLUS_TRAP_HANDLER\n") if trap else (0, b"")
    if (result.returncode, result.stdout.replace(b"\r\n", b"\n")) != expected or result.stderr:
        raise RuntimeError(f"{name}: {result}")


def negative_control(args, source):
    # Instrument only a private copy. The first call ends at a five-byte array.
    anchor = "while (cytlus_io_len != 0) {"
    if source.count(anchor) != 1:
        raise RuntimeError("missing or ambiguous UTF-8 loop")
    if args.sanitize == "address":
        statement = "volatile unsigned char overread = cytlus_io_ptr[cytlus_io_len];"
        diagnostic = (b"AddressSanitizer: stack-buffer-overflow", b"READ of size 1")
    else:
        statement = "volatile int32_t n = INT32_MAX; n += 1;"
        diagnostic = (b"runtime error: signed integer overflow",)
    run_case(args, "control", source.replace(anchor, statement + "\n    " + anchor),
             False, diagnostic)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--cc", required=True)
    parser.add_argument("--sanitize", choices=("address", "undefined"), required=True)
    parser.add_argument("--scratch", type=Path, required=True)
    args = parser.parse_args()
    args.scratch = args.scratch.resolve()
    args.scratch.mkdir(parents=True)
    for case in CASES:
        fixture = ROOT / "tests/e2e/cases" / (case + ".cyt")
        # The normal E2E suite checks hosted abort. Use an exact marker for traps here.
        if case == "97_str_bounds":
            source = subprocess.check_output([args.compiler, fixture]).decode("utf-8")
            run_case(args, case + "-hosted", source, False)
            negative_control(args, source)
        source = subprocess.check_output([args.compiler, "--freestanding", fixture]).decode("utf-8")
        run_case(args, case + "-free", source, True)


if __name__ == "__main__":
    main()
