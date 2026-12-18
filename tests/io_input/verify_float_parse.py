"""Observe production float conversion, normalization, midpoint and mock integrity controls."""
import argparse
import os
from pathlib import Path
import subprocess
import re
import statistics
import sys

HERE = Path(__file__).resolve().parent
sys.path.append(str(HERE.parent / "io_printf"))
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


def check_real(executable, kinds, statuses=None):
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
            if statuses is not None:
                statuses[str(actual[0])] += 1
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
        executable = driver_build(args, name + ".exe", ["FLOAT_DRIVER_REAL"])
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


# Inspect only production fragments; locale setup belongs to the test driver.
FORBIDDEN_LOCALE = re.compile(r"\b(?:strto(?:d|f|ld|d_l|f_l|ld_l)|ato[fi]|(?:is|to)(?:alnum|alpha|blank|cntrl|digit|graph|lower|print|punct|space|upper|xdigit)|localeconv|setlocale|newlocale|uselocale|duplocale|freelocale|_strtod_l|_strtof_l|_create_locale)\b")


def check_locale_source(runtime):
    for name in ("parse_float", "parse_f32", "parse_f64"):
        begin, end = f"/* cytlus-io:begin {name} */", f"/* cytlus-io:end {name} */"
        assert runtime.count(begin) == runtime.count(end) == 1, name
        fragment = runtime.split(begin)[1].split(end)[0]
        # Consume comments and complete escaped C literals before scanning tokens.
        code = re.sub(r"""/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'""", ' ', fragment, flags=re.S)
        match = FORBIDDEN_LOCALE.search(code)
        assert match is None, (name, match.group() if match else "")


def check_locale_controls(runtime):
    marker = "/* cytlus-io:begin parse_float */"
    harmless = """/* strtod setlocale */ "localeconv"; 's'; // isspace\n"""
    check_locale_source(runtime.replace(marker, marker + harmless, 1))
    for name in ("parse_float", "parse_f32", "parse_f64"):
        marker = f"/* cytlus-io:begin {name} */"
        for token in ("strtod", "strtof", "isspace", "isdigit", "localeconv", "setlocale"):
            try:
                check_locale_source(runtime.replace(marker, marker + f"\n{token}(0);", 1))
            except AssertionError:
                continue
            raise AssertionError(("static control escaped", name, token))
    print("PASS locale static scan; negative controls=18; comments/literals ignored")


def check_locales(executable, locale_name):
    count = 0
    locales = []
    texts = [(b"1.5", True), (b"1,5", False)]
    texts += [(bytes([c]) + b"1.5" + bytes([c]), True) for c in (9, 10, 11, 12, 13, 32)]
    texts += [(space + b"1.5" + space, False) for space in (b"\xa0", b"\xc2\xa0", b"\xe2\x80\x83", b"\x85")]
    for locale, decimal in (("C", "."), (locale_name, ",")):
        for kind in ("f32", "f64"):
            for raw, valid in texts:
                result = subprocess.run([str(executable), kind, str(len(raw)), "0", str(len(raw)), locale, decimal], input=raw, capture_output=True, timeout=15)
                if result.returncode == 10:
                    print(f"UNRUN locale={locale} environment={os.name} reason={result.stderr.decode(errors='replace').strip()}")
                    raise SystemExit(3)
                assert result.returncode == 0 and not result.stderr, (locale, result)
                bits = "3fc00000" if kind == "f32" else "3ff8000000000000"
                expected = f"0 {bits} 1 1 1\n" if valid else "1 - 1 1 1\n"
                assert result.stdout == expected.encode(), (locale, kind, raw, result.stdout, expected)
                count += 1
        locales.append({"locale": locale, "decimal_point": decimal, "inputs": len(texts)*2, "returncode": result.returncode})
        print(f"PASS locale={locale} decimal_point={decimal} observations={len(texts)*2} exit=0")
    # Invalid arguments/input ensure locale setup fails before any conversion/read.
    missing = subprocess.run([str(executable), "f32", "1", "0", "1", "cytlus_missing_locale_2_5", ","], input=b"", capture_output=True, timeout=15)
    assert missing.returncode == 10 and missing.stdout == b"" and b"locale unavailable:" in missing.stderr, missing
    wrong = subprocess.run([str(executable), "f32", "1", "0", "1", "C", ","], input=b"", capture_output=True, timeout=15)
    assert wrong.returncode == 11 and wrong.stdout == b"" and b"unexpected decimal point:" in wrong.stderr, wrong
    print(f"PASS locale observations={count}; missing locale exit=10 and wrong decimal exit=11 before conversion")
    return {"inputs": count, "locales": locales, "negative_controls": 20}


def run_locale(args):
    runtime = (HERE.parents[1] / "src/codegen/io_runtime.c").read_text(encoding="utf-8")
    check_locale_source(runtime)
    check_locale_controls(runtime)
    fragments = []
    for name in ("parse_float", "parse_f32", "parse_f64"):
        fragments.append("#ifdef CYTLUS_IO_" + name.upper() + "\n" + runtime.split("/* cytlus-io:begin " + name + " */")[1].split("/* cytlus-io:end " + name + " */")[0] + "\n#endif\n")
    (args.work_dir / "normalize_runtime.h").write_text("\n".join(fragments), encoding="utf-8")
    executable = driver_build(args, "locale.exe", ["FLOAT_DRIVER_REAL", "FLOAT_DRIVER_LOCALE"])
    return check_locales(executable, args.locale_name or ("German" if os.name == "nt" else "de_DE.UTF-8"))



def instrument_performance(fragment):
    """Instrument a test copy only; count executed work and independent t visits."""
    replacements = (
        ("cache->used = 1;", "++perf_builds;\n    cache->used = 1;"),
        ("if (a) m +=", "if (perf_steps && perf_last_t != t) ++perf_changes;\n"
         "    if (perf_steps && perf_last_t == t) ++perf_repeats;\n"
         "    perf_last_t = t;\n    ++perf_steps;\n    if (a) m +="),
    )
    for old, new in replacements:
        assert fragment.count(old) == 1, old
        fragment = fragment.replace(old, new)
    return ("static unsigned perf_steps, perf_changes, perf_builds, perf_repeats;\n"
            "static int perf_last_t;\n" + fragment)


def performance_cases():
    from float_reference import boundary_cases, reference
    boundaries = list(boundary_cases())
    for kind in ("f32", "f64"):
        long = [c[2] for c in boundaries if c[:2] == (kind, "late-sticky" if kind == "f32" else "late-midpoint")][-1]
        texts = (("normal", b"1.5"),
                 ("minimum-subnormal", b"1e-45" if kind == "f32" else b"5e-324"),
                 ("maximum-finite", b"3.40282346638528859811704183484516925440e38" if kind == "f32" else b"1.797693134862315708145274237317043567981e308"),
                 ("long-midpoint", long),
                 ("cancellation", b"1" + b"0" * 10000 + b"e-10000"),
                 ("early-low", b"1e-9999"), ("early-high", b"1e9999"))
        for name, text in texts:
            status, bits = reference(text, kind)
            yield kind, name, text, {"Ok": 0, "Invalid": 1, "OutOfRange": 2}[status], bits or 0


def driver_build(args, name, defines):
    from generated import build
    driver = (HERE / "test_float_parse.c").read_text(encoding="utf-8")
    (args.work_dir / "driver.c").write_bytes(driver.encode())
    executable = build(args.work_dir.resolve(), (args.cc, args.std, args.opt),
                       source="driver.c", defines=defines)
    target = args.work_dir.resolve() / name
    executable.replace(target)
    return target


def performance_build(args, fragment, counted, name=None):
    (args.work_dir / "normalize_runtime.h").write_bytes(
        (instrument_performance(fragment) if counted else fragment).encode())
    defines = ["FLOAT_DRIVER_PERFORMANCE"]
    if counted:
        defines.append("FLOAT_DRIVER_COUNTERS")
    return driver_build(args, name or ("counted.exe" if counted else "benchmark.exe"), defines)


def performance_observe(executable, case):
    kind, name, text, status, bits = case
    result = subprocess.run([str(executable), kind, str(len(text)), f"{bits:x}", str(status)],
                            input=text, capture_output=True, timeout=120)
    assert result.returncode == 0 and not result.stderr, (kind, name, result)
    return result.stdout.decode().splitlines()


def performance_samples(executable, case):
    lines = performance_observe(executable, case)
    assert len(lines) == 5, lines
    samples = []
    for line in lines:
        tag, elapsed, count, per = line.split()
        assert tag == "sample" and float(elapsed) >= .100 and int(count) > 0, line
        print(f"batch {case[0]} {case[1]} {line}", flush=True)
        samples.append(float(per))
    return samples


def run_performance(args):
    runtime = (HERE.parents[1] / "src/codegen/io_runtime.c").read_text(encoding="utf-8")
    fragment = runtime.split("/* cytlus-io:begin parse_float */")[1].split("/* cytlus-io:end parse_float */")[0]
    cases = list(performance_cases())
    counters, timings = [], []
    executable = performance_build(args, fragment, True)
    for case in cases:
        kind, name = case[:2]
        lines = performance_observe(executable, case)
        tag, steps, changes, builds, repeats = lines[0].split()
        steps, changes, builds, repeats = map(int, (steps, changes, builds, repeats))
        assert tag == "counts" and len(lines) == 1, lines
        if name.startswith("early"):
            assert (steps, changes, builds, repeats) == (0, 0, 0, 0), lines
        else:
            assert 0 < steps <= (64 if kind == "f64" else 32), lines
            assert builds == 1 + changes and repeats + changes == steps - 1, lines
            if name == "minimum-subnormal":
                assert repeats > 0, lines
        counters.append(dict(kind=kind, name=name, steps=steps, changes=changes, builds=builds, repeats=repeats))
        print(kind, name, lines[0], flush=True)
    # A deliberately rebuilt same-t power must violate the independent visit count.
    condition = "if (!cache->valid || cache->exponent != t)"
    assert fragment.count(condition) == 1
    faulty = fragment.replace(condition, "if (1)")
    executable = performance_build(args, faulty, True, "rebuild-mutant.exe")
    for case in cases:
        if case[1] == "minimum-subnormal":
            fields = performance_observe(executable, case)[0].split()
            steps, changes, builds, repeats = map(int, fields[1:])
            assert repeats > 0 and builds == steps and builds != changes + 1, fields
            print(f"negative-control repeated rebuild {case[0]} detected: {fields}", flush=True)
    executable = performance_build(args, fragment, False)
    assert "perf_steps" not in (args.work_dir / "normalize_runtime.h").read_text()
    for case in cases:
        if case[1].startswith("early"):
            continue
        samples = performance_samples(executable, case)
        median = statistics.median(samples)
        timings.append(dict(kind=case[0], name=case[1], samples_s=samples, median_s=median, maximum_s=max(samples)))
        print(f"benchmark {args.cc}/{args.std}/{args.opt} {case[0]} {case[1]} samples_s={samples} median_ms={median*1000:.6f} max_ms={max(samples)*1000:.6f}", flush=True)
        if median > .001:
            again = performance_samples(executable, case)
            print(f"retest {case[:2]} samples_s={again} median_ms={statistics.median(again)*1000:.6f} max_ms={max(again)*1000:.6f}; investigation=bounded exact midpoint arithmetic and full input scan; accepted by mandatory count constraints, timing is advisory", flush=True)

    return {"inputs": len(cases), "counters": counters, "timings": timings}


def float_client_source(kind, mode):
    '''Self-contained public clients with hand calculated arithmetic results.'''
    common = r'''import io;
fn number(text: &[u8]) -> std.Result<KIND, io.ParseFloatError> {
    let value = io.parse_KIND(&text)?;
    return std.Result::<KIND, io.ParseFloatError>::Ok(value + 0.5KIND);
}
fn report(text: &[u8]) {
    match (number(&text)) {
        std.Result::Ok(value) => io.print(value),
        std.Result::Err(io.ParseFloatError::Invalid()) => io.print("Invalid"),
        std.Result::Err(io.ParseFloatError::OutOfRange()) => io.print("OutOfRange"),
    };
    io.print("\n");
}
'''
    if mode == "lines":
        body = r'''fn main() -> i32 {
    let mut buf: [u8; 32] = [ZEROES];
    while (true) {
        let std.Result::Ok(line) = io.read_line(&mut buf) else { return 10; };
        let std.Option::Some(n) = line else { io.print("EOF\n"); return 0; };
        let original = buf;
        report(&buf[0..n]);
        let mut i: i64 = 0;
        while (i < 32) {
            if buf[i] != original[i] { return 11; }
            i = i + 1;
        }
    }
    return 13;
}
'''
    elif mode == "ranges":
        body = r'''fn main() -> i32 {
    let text = " \t+01.25e1\r\n";
    report(&text.bytes);
    let mut buf: [u8; 7] = [255, 45, 46, 53, 120, 0, 254];
    let original = buf;
    report(&buf[1..4]);
    report(&buf[1..6]);
    report(&buf[2..2]);
    let invalid = "1e9999x";
    report(&invalid.bytes);
    let mut i: i64 = 0;
    while (i < 7) {
        if buf[i] != original[i] { return 11; }
        i = i + 1;
    }
    return 0;
}
'''
    else:
        body = r'''fn main() -> i32 {
    let mut buf: [u8; 32] = [ZEROES];
    let std.Result::Ok(line) = io.read_line(&mut buf) else { return 10; };
    let std.Option::Some(n) = line else { return 12; };
    let mut code: i32 = 13;
    match (number(&buf[0..n])) {
        std.Result::Ok(value) => { io.print(value); code = 0; },
        std.Result::Err(io.ParseFloatError::Invalid()) => { io.print("Invalid"); code = 21; },
        std.Result::Err(io.ParseFloatError::OutOfRange()) => { io.print("OutOfRange"); code = 22; },
    };
    return code;
}
'''
    return (common + body).replace("KIND", kind).replace("ZEROES", ", ".join(["88"] * 32))


def compile_float_clients(args):
    """Generate once, then pass directories to run_float_clients for each matrix row.

    args uses the existing generated.generate compiler/output contract.
    """
    import sys
    sys.path.append(str(HERE.parent / "io_printf"))
    from generated import generate as generate_client

    return {f"float_{kind}_{mode}": generate_client(
        args, f"float_{kind}_{mode}", float_client_source(kind, mode))
        for kind in ("f32", "f64") for mode in ("lines", "ranges", "exit")}


def float_client_cases(kind, mode):
    """Input bytes, exact output and exit independent of production conversion."""
    big, small = (b"1e40", b"-1e-50") if kind == "f32" else (b"2e308", b"-1e-999")
    if mode == "ranges":
        return [(b"", b"13.0\n0.0\nInvalid\nInvalid\nInvalid\n", 0)]
    if mode == "exit":
        return [(b"1.25", b"1.75", 0), (b"\n", b"Invalid", 21),
                (b"x\n", b"Invalid", 21), (big, b"OutOfRange", 22),
                (small, b"OutOfRange", 22), (b"", b"", 12)]
    return [(b"", b"EOF\n", 0), (b"\n", b"Invalid\nEOF\n", 0),
            (b"1.25", b"1.75\nEOF\n", 0),
            (b"123.5\r\n2\n-.5", b"124.0\n2.5\n0.0\nEOF\n", 0),
            (b"x\n1.5\n" + big + b"\n2\n" + small + b"\n3",
             b"Invalid\n2.0\nOutOfRange\n2.5\nOutOfRange\n3.5\nEOF\n", 0),
            (b"1\x00\n4\n", b"Invalid\n4.5\nEOF\n", 0),
            (b" \t\v\f\r\n", b"Invalid\nEOF\n", 0)]


def run_float_clients(clients, config):
    """Build every public client and check bytes, stderr and process exit."""
    from generated import build as build_client
    from stdin_runner import check as check_client

    expected = {f"float_{kind}_{mode}" for kind in ("f32", "f64")
                for mode in ("lines", "ranges", "exit")}
    if set(clients) != expected:
        raise AssertionError("missing or unexpected float client")
    count = 0
    for name, directory in clients.items():
        _, kind, mode = name.split("_")
        exe = build_client(directory, config)
        for data, output, code in float_client_cases(kind, mode):
            check_client(exe, data, output, code=code)
            count += 1
    print("PASS float clients", *config, f"clients={len(clients)} cases={count}", flush=True)
    return {"clients": len(clients), "cases": count, "inputs": count, "exit_mismatches": 0,
            "output_mismatches": 0}



def roundtrip_bits(kind):
    import random
    width, fraction, exponent = (32, 23, 8) if kind == "f32" else (64, 52, 11)
    sign = 1 << (width - 1)
    infinity = ((1 << exponent) - 1) << fraction
    edges = [0, 1, 2, (1 << fraction) - 1, 1 << fraction,
             (1 << fraction) + 1, infinity - 1, infinity,
             infinity + 1, infinity + (1 << (fraction - 1))]
    edges += [e << fraction for e in range(1, (1 << exponent) - 1)]
    edges += [(e << fraction) - 1 for e in range(1, (1 << exponent) - 1)]
    rng = random.Random(0x4359544C5553 + width)
    return list(dict.fromkeys(edges + [v | sign for v in edges]
                              + [rng.getrandbits(width) for _ in range(256)]))


def roundtrip_source(kind, mode):
    prelude = ('import io;\nextern "C" fn decode(bits: UINT) -> KIND;\n'
               'extern "C" fn observe(value: KIND);\n').replace(
                   "UINT", "u32" if kind == "f32" else "u64").replace("KIND", kind)
    if mode == "print":
        integer = "u32" if kind == "f32" else "u64"
        body = "".join(f'io.print(decode({bits}{integer})); io.print("\\n");\n'
                       for bits in roundtrip_bits(kind))
        return prelude + 'fn main() -> i32 {\n' + body + 'return 0;\n}\n'
    return prelude + r'''fn main() -> i32 {
    let mut buf: [u8; 128] = [ZEROES];
    while (true) {
        let std.Result::Ok(line) = io.read_line(&mut buf) else { return 10; };
        let std.Option::Some(n) = line else { return 0; };
        let std.Result::Ok(value) = io.parse_KIND(&buf[0..n]) else { return 11; };
        observe(value);
    }
    return 12;
}
'''.replace("KIND", kind).replace("ZEROES", ", ".join(["0"] * 128))


def compile_roundtrip(args):
    import sys
    sys.path.append(str(HERE.parent / "io_printf"))
    from generated import generate
    clients = {}
    for kind in ("f32", "f64"):
        ctype, uint, fmt = (("float", "uint32_t", '"%08" PRIx32') if kind == "f32"
                           else ("double", "uint64_t", '"%016" PRIx64'))
        bridge = ('#include <stdint.h>\n#include <inttypes.h>\n#include <string.h>\n'
                  '#include <stdio.h>\n#include "generated.c"\n'
                  f'{ctype} decode({uint} bits) {{ {ctype} value; '
                  'memcpy(&value, &bits, sizeof value); return value; }\n'
                  f'void observe({ctype} value) {{ {uint} bits; '
                  'memcpy(&bits, &value, sizeof bits); '
                  f'printf({fmt} "\\n", bits); }}\n')
        for mode in ("print", "parse"):
            name = f"roundtrip_{kind}_{mode}"
            clients[name] = generate(args, name, roundtrip_source(kind, mode),
                                     files={"driver.c": bridge})
    return clients


def check_roundtrip_bits(kind, expected, observed):
    if len(expected) != len(observed):
        raise AssertionError(("roundtrip count", kind, len(expected), len(observed)))
    fraction, infinity = (23, 0x7f800000) if kind == "f32" else (52, 0x7ff0000000000000)
    mask = (1 << fraction) - 1
    for index, (original, actual) in enumerate(zip(expected, observed)):
        if original & infinity == infinity and original & mask:
            valid = actual & infinity == infinity and bool(actual & mask)
        else:
            valid = original == actual
        if not valid:
            raise AssertionError(("roundtrip bits", kind, index, hex(original), hex(actual)))


def roundtrip_controls(kind, expected, observed):
    controls = (observed[:-1], [observed[0] ^ 1, *observed[1:]])
    for name, changed in zip(("missing", "one-bit"), controls):
        try:
            check_roundtrip_bits(kind, expected, changed)
        except AssertionError:
            print(f"PASS roundtrip negative-control {kind} {name}", flush=True)
        else:
            raise AssertionError(("roundtrip control escaped", kind, name))


def run_roundtrip(clients, config):
    from generated import build
    expected_names = {f"roundtrip_{kind}_{mode}" for kind in ("f32", "f64")
                      for mode in ("print", "parse")}
    if set(clients) != expected_names:
        raise AssertionError("missing or unexpected roundtrip client")
    count = 0
    for kind in ("f32", "f64"):
        printer = build(clients[f"roundtrip_{kind}_print"], config, source="driver.c")
        parser = build(clients[f"roundtrip_{kind}_parse"], config, source="driver.c")
        printed = subprocess.run([printer], capture_output=True, timeout=120)
        expected = roundtrip_bits(kind)
        assert printed.returncode == 0 and not printed.stderr, printed
        assert len(printed.stdout.splitlines()) == len(expected), (kind, "printed count")
        assert printed.stdout.endswith(b"\n"), (kind, "unterminated print")
        parsed = subprocess.run([parser], input=printed.stdout, capture_output=True, timeout=120)
        assert parsed.returncode == 0 and not parsed.stderr, parsed
        lines = parsed.stdout.splitlines()
        digits = 8 if kind == "f32" else 16
        assert all(re.fullmatch(rb"[0-9a-f]{%d}" % digits, line) for line in lines), lines
        observed = [int(line, 16) for line in lines]
        check_roundtrip_bits(kind, expected, observed)
        roundtrip_controls(kind, expected, observed)
        suffix = "-".join(config)
        (printer.parent / f"{suffix}-printed.bin").write_bytes(printed.stdout)
        (parser.parent / f"{suffix}-bits.txt").write_bytes(parsed.stdout)
        print("PASS roundtrip", *config, kind, f"inputs={len(expected)} outputs={len(observed)} bit_mismatches=0 status=Ok exit=0", flush=True)
        count += len(expected)
    return {"clients": 4, "cases": count, "inputs": count, "bit_mismatches": 0,
            "exit_mismatches": 0, "negative_controls": 4}


def runtime_fragments():
    runtime = (HERE.parents[1] / "src/codegen/io_runtime.c").read_text(encoding="utf-8")
    return "\n".join("#ifdef CYTLUS_IO_" + name.upper() + "\n" +
                     runtime.split("/* cytlus-io:begin " + name + " */")[1].split(
                         "/* cytlus-io:end " + name + " */")[0] + "\n#endif\n"
                     for name in ("parse_float", "parse_f32", "parse_f64"))


def run_unit(args):
    from collections import Counter
    fragment = runtime_fragments()
    (args.work_dir / "normalize_runtime.h").write_bytes(fragment.encode())
    statuses = Counter()
    count = 0
    for mode, kinds in (("F32", ("f32",)), ("F64", ("f64",)), ("BOTH", ("f32", "f64"))):
        defines = ["FLOAT_DRIVER_REAL"]
        if mode != "BOTH":
            defines.append("FLOAT_DRIVER_ONLY_" + mode)
        executable = driver_build(args, mode + ".exe", defines)
        count += check_real(executable, kinds, statuses)
    check_rounding_controls(fragment, args)
    common = fragment.split("#ifdef CYTLUS_IO_PARSE_F32")[0]
    (args.work_dir / "normalize_runtime.h").write_bytes(common.encode())
    normalized = driver_build(args, "normalize.exe", ["FLOAT_DRIVER_NORMALIZE"])
    count += check_normalization(normalized)
    midpoint = driver_build(args, "midpoint.exe", ["FLOAT_DRIVER_MIDPOINT"])
    count += check_midpoints(midpoint)
    for fault in range(9):
        executable = driver_build(args, f"mock-{fault}.exe", [f"FLOAT_DRIVER_FAULT={fault}"])
        try:
            observed = check(executable)
        except AssertionError:
            if not fault:
                raise
        else:
            if fault:
                raise AssertionError(f"negative-control {fault} escaped")
            count += observed
    return {"inputs": count, "states": dict(statuses), "bit_mismatches": 0,
            "negative_controls": 11}


def compile_minimal(args):
    from generated import generate
    return {kind: generate(args, "minimal_" + kind,
            'import io;\nfn main() -> i32 {\n'
            'let bytes: [u8; 3] = [49, 46, 53];\n'
            'let std.Result::Ok(value) = io.parse_' + kind +
            '(&bytes) else { return 1; };\n'
            'if (value == 1.5' + kind + ') { return 0; }\nreturn 2;\n}\n')
            for kind in ("f32", "f64")}


def run_minimal(programs, config):
    from generated import build, check as check_program
    assert set(programs) == {"f32", "f64"}, "missing minimal program"
    for kind, directory in programs.items():
        source = (directory / "generated.c").read_text(encoding="utf-8")
        assert source.index("#include <stdint.h>") < source.index("uint64_t"), kind
        other = "f64" if kind == "f32" else "f32"
        assert "cytlus_io_parse_" + other + "(" not in source, kind
        check_program(build(directory, config))
    return {"inputs": len(programs), "builds": len(programs)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--cc", default="gcc")
    parser.add_argument("--std", default="c99")
    parser.add_argument("--opt", default="O2")
    parser.add_argument("--roundtrip", action="store_true")
    parser.add_argument("--clients", action="store_true")
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--normalize", action="store_true")
    parser.add_argument("--midpoint", action="store_true")
    parser.add_argument("--real", action="store_true")
    parser.add_argument("--locale", action="store_true")
    parser.add_argument("--locale-name")
    parser.add_argument("--performance", action="store_true")
    args = parser.parse_args()
    args.work_dir.mkdir(parents=True, exist_ok=True)
    if args.roundtrip:
        if args.compiler is None:
            parser.error("--roundtrip requires --compiler")
        args.compiler = args.compiler.resolve(strict=True)
        args.output = args.work_dir.resolve()
        run_roundtrip(compile_roundtrip(args), (args.cc, args.std, args.opt))
        return
    if args.clients:
        if args.compiler is None:
            parser.error("--clients requires --compiler")
        args.compiler = args.compiler.resolve(strict=True)
        args.output = args.work_dir.resolve()
        clients = compile_float_clients(args)
        run_float_clients(clients, (args.cc, args.std, args.opt))
        return
    if args.performance:
        run_performance(args)
        return
    if args.locale:
        run_locale(args)
        return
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
