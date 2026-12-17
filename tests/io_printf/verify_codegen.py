"""Build generated hosted C and check raw output from each format helper."""

from collections import Counter
import argparse
import os
import subprocess
from pathlib import Path

from generated import build, check

STRICT = ["-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-Wunused", "-Werror"]
MIXED = r'"%-6s|%4d", "ab", -7i8'
EXPECTED = b"ab    |  -7"


def printf_cases():
    for name, arguments, output in [
        ("empty", '""', b""),
        ("literal", r'"%%\0\"\\??/\n"', b'%\0"\\??/\n'),
        ("integers", '"%d %i %+05d %#x %#X %#o %u", -128i8, -9i16, 42, 42u8, 42u16, 8u32, 18446744073709551615u64',
         b"-128 -9 +0042 0x2a 0X2A 010 18446744073709551615"),
        ("mixed", MIXED, EXPECTED),
        ("float32", '"%.20f", 0.1f32', b"0.10000000149011611938"),
        ("float_flags", '"%+08.2F|%#.0E|%#G", -0.001, 9.5, 999999.5', b"-0000.00|1.E+01|1.00000E+06"),
        ("float_chunk", '"%.600f", 0.5', b"0.5" + b"0" * 599),
        ("chunk", '"%512s", "x"', b" " * 511 + b"x"),
        ("text", r'"%.4s", "a\0あ"', b"a\0"),
    ]:
        yield name, f"""import io;
fn main() -> i32 {{
    return match (io.printf({arguments})) {{
        std.Result::Ok(_) => 0, std.Result::Err(_) => 1
    }};
}}""", output
    yield "floats", r'''import io;
fn main() {
    let x: f64 = 0.125;
    let y: f32 = 1.5;
    let z: f64 = 0.00001;
    io.printf("%.2f|%e|%g", x, y, z);
}
''', b"0.12|1.500000e+00|1e-05"
    yield "order", r'''import io;
fn main() { io.print("a"); io.printf("%d", 2); io.print("b"); io.printf("!"); }
''', b"a2b!"
    names = ("sink", "put", "pad", "drain", "int", "text")
    names += ("float", "float_big", "float_ratio", "float_mul", "float_cmp", "float_sub",
              "float_scale", "float_normalize", "float_decimal", "float_increment",
              "float_round", "float_exponent", "float_span")
    collisions = "".join(f"fn cytlus_io_fmt_{name}() {{}}\n" for name in names)
    yield "names", f"""import io;
{collisions}
#[export] fn show() {{ io.printf({MIXED}); io.printf("%g", 1.25); }}
fn main() {{ show(); }}""", EXPECTED + b"1.25"


def buffer_diff(data):
    return " || ".join(f"b[{i}] != {byte}" for i, byte in enumerate(data))


def sprintf_cases():
    for name, capacity, arguments, data in [
        ("exact", len(EXPECTED), MIXED, EXPECTED),
        ("short", len(EXPECTED) - 1, MIXED, None),
        ("spare", 5, r'"A\0%s", "B"', b"A\0B"),
        ("float_buffer", 11, '"%.2f|%G", 0.375f32, 1e6', b"0.38|1E+06"),
        ("float_short", 3, '"%.2f", 0.375', None),
        ("zero", 0, '""', b""),
        ("empty_buffer", 0, '"x"', None),
        ("empty_result", 2, '"%.0d", 0', b""),
    ]:
        size = capacity + 2
        initial = list(range(160, 160 + size))
        wanted = initial.copy()
        if data is not None:
            wanted[1:1 + len(data)] = data
        before = buffer_diff(initial)
        check = buffer_diff(wanted)
        success = "Ok(_) => false" if data is None else f"Ok(n) => n == {len(data)}"
        failure = "true" if data is None else "false"
        yield name, f"""import io;
#[export] fn show() -> i32 {{
    let mut b: [u8; {size}] = {initial};
    if {before} {{ return 3; }}
    let valid = match (io.sprintf(&mut b[1..{capacity + 1}], {arguments})) {{
        std.Result::{success},
        std.Result::Err(e) => match (e) {{ io.SprintfError::BufferTooSmall() => {failure} }},
    }};
    if !valid {{ return 1; }}
    if {check} {{ return 2; }}
    return 0;
}}
fn main() -> i32 {{ return show(); }}""", b""


def generate(compiler, case, source):
    case.mkdir()
    (case / "main.cyt").write_text(source, encoding="utf-8")
    command = [compiler, "main.cyt", "--emit-header", "exports.h"]
    print(subprocess.list2cmdline(command), case.name, flush=True)
    c = subprocess.run(command, cwd=case, check=True, stdout=subprocess.PIPE, timeout=30).stdout
    (case / "main.c").write_bytes(c)
    if "io.sprintf(" in source and any(name in c for name in (b"cytlus_io_fmt_drain", b"cytlus_io_write_bytes")):
        raise AssertionError((case.name, "buffer formatting included stream output"))
    header = (case / "exports.h").read_bytes()
    if any(part in header for part in (b"cytlus_io", b"print_", b"buffer_")):
        raise AssertionError((case.name, header))
    if "#[export]" in source and b"show(" not in header:
        raise AssertionError((case.name, header))


def check_output(case, expected, prefix, cc):
    executable = "out.exe" if os.name == "nt" and not prefix else "out"
    build = [*prefix, cc, *STRICT, "main.c", "-o", executable]
    print(subprocess.list2cmdline(build), flush=True)
    subprocess.run(build, cwd=case, check=True, timeout=60)
    program = [*prefix, "./" + executable] if prefix else [case / executable]
    run = subprocess.run(program, cwd=case, capture_output=True, timeout=15)
    if (run.returncode, run.stdout, run.stderr) != (0, expected, b""):
        raise AssertionError((case.name, run, expected))
    print("PASS", case.name, cc, repr(run.stdout), flush=True)


def verify(compiler, output, wsl=None, configs=None):
    counts = Counter()
    output.mkdir(parents=True)
    lanes = [([], "gcc"), ([], "clang")] if configs is None else []
    if wsl:
        lanes.extend([(["wsl", "--exec"], cc) for cc in ("gcc", wsl)])
    for name, source, expected in (*printf_cases(), *sprintf_cases()):
        case = output / name
        generate(compiler, case, source)
        for prefix, cc in lanes:
            check_output(case, expected, prefix, cc)
        if configs is not None:
            for config in configs:
                check(build(case, config, "main.c"), expected)
                counts[config] += 1
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--wsl", metavar="CLANG", help="also run WSL gcc and the given WSL clang executable")
    args = parser.parse_args()
    verify(args.compiler.resolve(), args.output.resolve(), args.wsl)
