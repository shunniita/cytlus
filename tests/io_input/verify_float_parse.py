"""Observe production float conversion, normalization, midpoint and mock integrity controls."""
import argparse
from pathlib import Path
import subprocess
import re

HERE = Path(__file__).resolve().parent
CASES = (
    (b"1", 0, 1, 0, "3f800000", "3ff0000000000000"),
    (b"x1y", 1, 1, 0, "3f800000", "3ff0000000000000"),
    (b"\xff1\x00", 1, 1, 0, "3f800000", "3ff0000000000000"),
    (b"\r\n\x1a1\xff", 3, 1, 0, "3f800000", "3ff0000000000000"),
    (b"", 0, 0, 1, "-", "-"),
    (b"garbage", 3, 0, 1, "-", "-"),
    (b"1\x00", 0, 2, 1, "-", "-"),
    (b"R", 0, 1, 2, "-", "-"),
    (b"N", 0, 1, 0, "7fc00000", "7ff8000000000000"),
    (b"-0", 0, 2, 0, "80000000", "8000000000000000"),
    (b"1" * 12000, 0, 12000, 1, "-", "-"),
)


def observe(executable, kind, raw, offset, length):
    """Keep process outcome separate from conversion status and bits."""
    result = subprocess.run(
        [str(executable), kind, str(len(raw)), str(offset), str(length)],
        input=raw, capture_output=True, timeout=15,
    )
    if result.returncode != 0 or result.stderr:
        raise AssertionError(f"process exit={result.returncode} stderr={result.stderr!r}")
    fields = result.stdout.decode("ascii").split()
    if len(fields) != 5 or result.stdout != (" ".join(fields) + "\n").encode():
        raise AssertionError(f"missing or extra result: {result.stdout!r}")
    status, bits, intact, guards, output = fields
    if status not in ("0", "1", "2") or (intact, guards, output) != ("1", "1", "1"):
        raise AssertionError(f"status/integrity: {fields}")
    width = 8 if kind == "f32" else 16
    if status == "0":
        if len(bits) != width or any(c not in "0123456789abcdef" for c in bits):
            raise AssertionError(f"invalid result bits: {bits}")
    elif bits != "-":
        raise AssertionError("failure exposed result bits")
    return int(status), bits


def check(executable):
    count = 0
    for kind, column in (("f32", 4), ("f64", 5)):
        for case in CASES:
            raw, offset, length, status = case[:4]
            actual = observe(executable, kind, raw, offset, length)
            assert actual == (status, case[column]), (kind, case, actual)
            count += 1
    return count


def check_normalization(executable):
    raw_cases = [b"", b" \t\n\v\f\r", b"+12", b"-.5", b"1.", b"01.25e-2",
                 b"1E+3", b"NaN", b"inf", b"-inf", b"+inf", b"nan", b".",
                 b"1e+", b"1 2", b"1,5", b"1_0", b"0x1p0", bytes.fromhex("efbc91efbc92"),
                 b"1\x00", b"1e9999x", b"0e99999x", b"-0e" + b"9" * 12000,
                 b"1" + b"0" * 10000 + b"e-10000",
                 b"0." + b"0" * 10000 + b"1e10001",
                 b"1" + b"0" * 799 + b"7e-800", b"1" + b"0" * 12000,
                 b"1e-99999999999999999999999999", b"1e9223372036854779904",
                 b"1e-9223372036854779904", b"\xc2\xa01", b"-0", b"+0.000E-99999"]
    raw_cases += [f"1e{k}".encode() for k in (-325, -324, -47, -46, 38, 39, 308, 309)]
    count = 0
    for wide in (False, True):
        for text in raw_cases:
            raw = b"\xff" + text + b"x\x00"
            result = subprocess.run([str(executable), "f64" if wide else "f32",
                                     str(len(raw)), "1", str(len(text))],
                                    input=raw, capture_output=True, timeout=15)
            assert result.returncode == 0 and not result.stderr, result
            fields = result.stdout.decode().split()
            trimmed = text.strip(b" \t\n\v\f\r")
            kind, negative, exponent, tail, digits = 0, 0, 0, 0, "0" * 800
            if trimmed in (b"NaN", b"inf", b"-inf"):
                status = 0
                kind = 2 if trimmed == b"NaN" else 3
                negative = int(trimmed == b"-inf")
            elif re.fullmatch(rb"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?", trimmed):
                negative = int(trimmed.startswith(b"-"))
                mantissa, *power = re.split(b"[eE]", trimmed.lstrip(b"+-"))
                coefficient = mantissa.replace(b".", b"")
                significant = coefficient.lstrip(b"0")
                if not significant:
                    status, kind = 0, 1
                else:
                    # Exponents longer than 30 digits cannot cancel these inputs.
                    explicit = (int(power[0]) if len(power[0]) < 30 else
                                (-10**30 if power[0].startswith(b"-") else 10**30)) if power else 0
                    exponent = (len(mantissa.split(b".")[0]) -
                                (len(coefficient) - len(significant)) - 1 + explicit)
                    exponent = max(-4096, min(4096, exponent))
                    status = 0 if ((-324 <= exponent <= 308) if wide else (-46 <= exponent <= 38)) else 2
                    digits = significant[:800].decode().ljust(800, "0")
                    tail = int(any(c != 48 for c in significant[800:]))
            else:
                status = 1
            expected = [str(status)]
            if status == 0:
                expected += list(map(str, (kind, negative, exponent, tail))) + [digits]
            assert fields == expected, (wide, text[:80], fields, expected)
            count += 1
    return count


def check_midpoints(executable):
    cases = []
    expected = []
    for wide, p, bias, maximum in ((0, 23, 127, 254), (1, 52, 1023, 2046)):
        for a in range(maximum + 1):
            for f in (0, (1 << p) - 1):
                bits = (a << p) | f
                # Independent rational construction: add exact adjacent values
                # then divide their sum by two, including virtual overflow value.
                def rational(b):
                    exponent, fraction = divmod(b, 1 << p)
                    m = fraction if exponent == 0 else (1 << p) + fraction
                    q = max(exponent, 1) - bias - p
                    return (m << q, 1) if q >= 0 else (m, 1 << -q)
                n, d = rational(bits)
                nn, dd = rational(bits + 1)
                numerator, denominator = n * dd + nn * d, 2 * d * dd
                while denominator > 1 and numerator % 2 == 0:
                    numerator //= 2
                    denominator //= 2
                power = denominator.bit_length() - 1
                digits = str(numerator * 5**power)
                expected.append((len(digits) - 1 - power, digits))
                cases.append(f"{wide} {bits:x}\n")
    result = subprocess.run([str(executable)], input="".join(cases).encode(),
                            capture_output=True, timeout=30)
    assert result.returncode == 0 and not result.stderr, result
    lines = result.stdout.decode().splitlines()
    assert len(lines) == len(expected), (len(lines), len(expected))
    lengths = []
    for case, line, wanted in zip(cases, lines, expected):
        exponent, digits = line.split()
        lengths.append(len(digits))
        assert (int(exponent), digits) == wanted, (case, line, wanted)
    assert max(lengths) == 768, max(lengths)
    return len(cases)


def check_real(executable, kinds):
    from float_reference import reference, boundary_cases
    cases = list(boundary_cases())
    for kind, name, text, wanted in cases:
        assert reference(text, kind) == wanted, (kind, name, "independent oracle")
    # Preserve prior cross-width inputs and add the expanded boundary corpus.
    texts = [b"1", b"NaN", b"inf", b"-inf", b"-0", b"-0e999999", b"1e-45",
             b"1e-324", b"9e-324", b"3e38", b"4e38", b"1e308", b"2e308",
             b"1e9999x", b"1\x00", b"+inf", b"", b"1e+", b"1" + b"0"*10000 + b"e-10000"]
    texts.extend(item[2] for item in cases)
    count = 0
    for kind in kinds:
        for text in texts:
            status, bits = reference(text, kind)
            if bits == "NaN":
                bits = 0x7fc00000 if kind == "f32" else 0x7ff8000000000000
            expected = ({"Ok": 0, "Invalid": 1, "OutOfRange": 2}[status],
                        format(bits, "08x" if kind == "f32" else "016x") if bits is not None else "-")
            raw = b"\xff" + text + b"x\x00"
            actual = observe(executable, kind, raw, 1, len(text))
            assert actual == expected, (kind, text[:80], actual, expected)
            count += 1
    return count


def check_rounding_controls(runtime, args):
    """Compile faulty conversions; unchanged hand oracles must reject them."""
    sticky = "return value->tail_nonzero ? 1 : 0;"
    narrow = "*out = result.value;"
    assert runtime.count(sticky) == 1
    # First round with the production f64 path, then round its value to f32.
    double_round = """*out = result.value;
        union { uint64_t bits; double value; } intermediate;
        int wide_status = cytlus_io_parse_float(ptr, len, 1, &intermediate.bits);
        if (wide_status) return wide_status;
        *out = (float)intermediate.value;"""
    assert runtime.count(narrow) == 2
    controls = (("sticky", runtime.replace(sticky, "return 0;"), ("f32", "f64")),
                ("double-round", runtime.replace(narrow, double_round, 1), ("f32",)))
    for name, faulty, kinds in controls:
        (args.work_dir / "normalize_runtime.h").write_text(faulty)
        executable = args.work_dir / (name + ".exe")
        subprocess.run([args.cc, "-I", str(args.work_dir.resolve()), "-std=" + args.std,
                        "-" + args.opt, "-Wall", "-Wextra", "-Werror", "-DFLOAT_DRIVER_REAL",
                        str(HERE / "test_float_parse.c"), "-o", str(executable)], check=True)
        from float_reference import boundary_cases
        for kind in kinds:
            case_name = "late-sticky" if kind == "f32" else "late-midpoint"
            # Last f64 late-midpoint is (2^54-3)*2^-1075 + 10^-1200.
            selected = [case for case in boundary_cases() if case[:2] == (kind, case_name)][-1]
            text, expected = selected[2:]
            wrong = "3f800000" if kind == "f32" else "001ffffffffffffe"
            actual = observe(executable, kind, b"\xff" + text + b"x\x00", 1, len(text))
            assert expected == ("Ok", int(wrong, 16) + 1), selected[:2]
            assert actual == (0, wrong), (name, kind, "unexpected mutant outcome", actual)
            print(f"negative-control {name} {kind}: {case_name} wrong={wrong} expected={expected[1]:x} detected")
    (args.work_dir / "normalize_runtime.h").write_text(runtime)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--cc", default="gcc")
    parser.add_argument("--std", default="c99")
    parser.add_argument("--opt", default="O2")
    parser.add_argument("--normalize", action="store_true")
    parser.add_argument("--midpoint", action="store_true")
    parser.add_argument("--real", action="store_true")
    args = parser.parse_args()
    args.work_dir.mkdir(parents=True, exist_ok=True)
    if args.real:
        runtime = (HERE.parents[1] / "src/codegen/io_runtime.c").read_text()
        fragments = []
        for name in ("parse_float", "parse_f32", "parse_f64"):
            fragments.append("#ifdef CYTLUS_IO_" + name.upper() + "\n" + runtime.split("/* cytlus-io:begin " + name + " */")[1].split("/* cytlus-io:end " + name + " */")[0] + "\n#endif\n")
        (args.work_dir / "normalize_runtime.h").write_text("\n".join(fragments))
        for mode, kinds in (("F32", ("f32",)), ("F64", ("f64",)), ("BOTH", ("f32", "f64"))):
            executable = args.work_dir / (mode + ".exe")
            command = [args.cc, "-I", str(args.work_dir.resolve()), "-std=" + args.std, "-" + args.opt, "-Wall", "-Wextra", "-Werror", "-DFLOAT_DRIVER_REAL"]
            if mode != "BOTH":
                command.append("-DFLOAT_DRIVER_ONLY_" + mode)
            subprocess.run(command + [str(HERE / "test_float_parse.c"), "-o", str(executable)], check=True)
            print(f"PASS real {mode} observations={check_real(executable, kinds)}")
        check_rounding_controls("\n".join(fragments), args)
        return
    if args.normalize or args.midpoint:
        executable = args.work_dir / "normalize.exe"
        runtime = (HERE.parents[1] / "src/codegen/io_runtime.c").read_text(encoding="utf-8")
        begin = "/* cytlus-io:begin parse_float */"
        end = "/* cytlus-io:end parse_float */"
        fragment = runtime.split(begin)[1].split(end)[0] if begin in runtime else ""
        (args.work_dir / "normalize_runtime.h").write_text(fragment, encoding="utf-8")
        subprocess.run([args.cc, "-I", str(args.work_dir.resolve()), "-std=" + args.std, "-" + args.opt, "-Wall", "-Wextra", "-Werror",
                        ("-DFLOAT_DRIVER_MIDPOINT" if args.midpoint else "-DFLOAT_DRIVER_NORMALIZE"), str(HERE / "test_float_parse.c"),
                        "-o", str(executable)], check=True)
        if args.midpoint:
            print(f"PASS midpoint observations={check_midpoints(executable)}; cache reuse/rebuild=PASS")
        else:
            print(f"PASS normalization observations={check_normalization(executable)}")
        return
    total = 0
    for fault in range(9):
        executable = args.work_dir / f"driver-{fault}.exe"
        command = [args.cc, "-std=" + args.std, "-" + args.opt, "-Wall", "-Wextra", "-Werror",
                   f"-DFLOAT_DRIVER_FAULT={fault}", str(HERE / "test_float_parse.c"),
                   "-o", str(executable)]
        subprocess.run(command, check=True)
        try:
            count = check(executable)
        except AssertionError as error:
            if fault == 0:
                raise
            print(f"negative-control {fault}: detected {error}")
        else:
            if fault:
                raise AssertionError(f"negative-control {fault} escaped")
            total = count
    print(f"PASS fixed mock observations={total}; negative controls=8")


if __name__ == "__main__":
    main()
