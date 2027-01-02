#!/usr/bin/env python3
"""Compile generated C without warnings and compare every conversion at its boundary values.

python3 tests/generated_c_warnings/checks.py --generated DIRECTORY --output NEW [--cc "gcc -std=c99 -O2" ...]

DIRECTORY is a run of tests/generated_c_warnings.rs: PROFILE/{conversions,lengths,arrays,user}.c.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import importlib.util
import itertools
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_string_runtime", HERE.parent / "owned_string/runtime.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)

FIXED = {
    **{f"i{bits}": (f"int{bits}_t", f"INT{bits}_MIN", f"INT{bits}_MAX") for bits in (8, 16, 32, 64)},
    **{f"u{bits}": (f"uint{bits}_t", "0", f"UINT{bits}_MAX") for bits in (8, 16, 32, 64)},
}
C_INTEGERS = {
    "c_char": ("char", "CHAR_MIN", "CHAR_MAX"),
    "c_schar": ("signed char", "SCHAR_MIN", "SCHAR_MAX"),
    "c_uchar": ("unsigned char", "0", "UCHAR_MAX"),
    "c_short": ("short", "SHRT_MIN", "SHRT_MAX"),
    "c_ushort": ("unsigned short", "0", "USHRT_MAX"),
    "c_int": ("int", "INT_MIN", "INT_MAX"),
    "c_uint": ("unsigned int", "0", "UINT_MAX"),
    "c_long": ("long", "LONG_MIN", "LONG_MAX"),
    "c_ulong": ("unsigned long", "0", "ULONG_MAX"),
    "c_longlong": ("long long", "LLONG_MIN", "LLONG_MAX"),
    "c_ulonglong": ("unsigned long long", "0", "ULLONG_MAX"),
    "size_t": ("size_t", "0", "SIZE_MAX"),
}
TYPES = {**FIXED, **C_INTEGERS}
PAIRS = [pair for pair in itertools.permutations(TYPES, 2) if set(pair) & set(C_INTEGERS)]
LITERAL = re.compile(r"(?<=[<>] )\((u?intmax_t)\)\{ (\w+) \}")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def is_msvc(configuration):
    return configuration.split()[0] == "cl"


def is_gcc(configuration):
    return "gcc" in Path(configuration.split()[0]).name


def with_char_signs(configurations):
    """The sign of `char` changes the checks, so every GCC and Clang configuration also runs with the other one."""
    return [full for plain in configurations
            for full in ([plain] if is_msvc(plain) else [plain, f"{plain} -funsigned-char"])]


def old_form(code):
    """The checks as they were before this feature: each bound is a constant in parentheses."""
    code, count = LITERAL.subn(r"(\1)(\2)", code)
    require(count, "no conversion check has the new form")
    return code


def with_unused_temporary(code):
    code, count = re.subn(r"(?m)^(static .* literal_0\(void\) \{)$", r"\1\n    cytlus_array_i32_2 cytlus_unused;", code)
    require(count == 1, "the first array literal is not found")
    return code


def compile_only(configuration, profile, source, directory, flags=("-Wall", "-Wextra", "-Werror", "-pedantic-errors")):
    directory.mkdir(parents=True)
    target = directory / "object.o"
    if is_msvc(configuration):
        command = [*configuration.split(), "/nologo", "/utf-8", "/W3", "/c", str(source), f"/Fo{target}"]
    else:
        command = [*configuration.split(), *flags, *(["-ffreestanding"] if profile == "freestanding" else []),
                   "-c", str(source), "-o", str(target)]
    result = runner.execute(command, directory / "compile", 120)
    return result, bytes.fromhex(result["stderr"]).decode("utf-8", "replace"), target


def check_warnings(generated, output, configuration, profile, number):
    """The files compile without a warning, and the same files with one of the old defects do not."""
    count = 0
    # The sign of `char` cannot change the array literals.
    arrays = "-funsigned-char" not in configuration.split()
    for name in ("conversions", "lengths", "arrays") if arrays else ("conversions", "lengths"):
        source = generated / profile / f"{name}.c"
        directory = output / f"{number}-{profile}-{source.stem}"
        result, errors, _ = compile_only(configuration, profile, source, directory)
        require(result["exit"] == 0, f"{configuration} {profile} {source.name}:\n{errors[:2000]}")
        count += 1
    for name in ("conversions", "lengths"):
        directory = output / f"{number}-{profile}-{name}-old"
        source = output / f"{number}-{profile}-{name}-old.c"
        source.write_text(old_form((generated / profile / f"{name}.c").read_text("utf-8")), "utf-8", newline="\n")
        result, errors, _ = compile_only(configuration, profile, source, directory)
        if is_gcc(configuration):
            refused = result["exit"] not in (0, None) and not result["timed_out"]
            require(refused and "type-limits" in errors, f"{configuration}: GCC accepts the old {name}")
        else:
            require(result["exit"] == 0, f"{configuration}: {errors[:2000]}")
        count += 1
    if not arrays:
        return count
    source = output / f"{number}-{profile}-arrays-unused.c"
    source.write_text(with_unused_temporary((generated / profile / "arrays.c").read_text("utf-8")), "utf-8", newline="\n")
    result, errors, _ = compile_only(configuration, profile, source, output / f"{number}-{profile}-arrays-unused")
    refused = result["exit"] not in (0, None) and not result["timed_out"]
    require(refused and re.search(r"error: unused variable .cytlus_unused\W", errors), f"{configuration}: an unused temporary is accepted")
    # The variable that the user wrote looks like a temporary, but its warning stays.
    source = generated / profile / "user.c"
    result, errors, _ = compile_only(configuration, profile, source, output / f"{number}-{profile}-user", ("-Wall", "-Wextra"))
    found = re.findall(r"warning: (.*)", errors)
    require(result["exit"] == 0 and len(found) == 1 and re.search(r"unused variable .cytlus_temp5\W", found[0]), f"{configuration}: {found}")
    return count + 2


COMPARISON = """#include <limits.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
static int old_stop, new_stop, failures;
void old_handler(void);
void new_handler(void);
void old_handler(void) { old_stop++; }
void new_handler(void) { new_stop++; }
/* 値を符号と絶対値で持ち、どの整数型の境界も C の変換を経ずに比べる。 */
typedef struct { int negative; uintmax_t size; } Number;
static Number of_signed(intmax_t v) {
    Number n;
    n.negative = v < 0;
    n.size = v < 0 ? (uintmax_t)0 - (uintmax_t)v : (uintmax_t)v;
    return n;
}
static Number of_unsigned(uintmax_t v) { Number n; n.negative = 0; n.size = v; return n; }
static int at_most(Number a, Number b) {
    if (a.negative != b.negative) { return a.negative; }
    return a.negative ? a.size >= b.size : a.size <= b.size;
}
static int same(Number a, Number b) { return a.negative == b.negative && a.size == b.size; }
static Number above(Number a) {
    if (!a.negative) { a.size++; } else if (--a.size == 0) { a.negative = 0; }
    return a;
}
static Number below(Number a) {
    if (a.negative || a.size == 0) { a.negative = 1; a.size++; } else { a.size--; }
    return a;
}
static void candidates(Number *c, Number low, Number high, Number target_low, Number target_high) {
    c[0] = low; c[1] = high; c[2] = target_low; c[3] = target_high;
    c[4] = below(target_low);
    c[5] = target_high.size == UINTMAX_MAX ? target_high : above(target_high);
    c[6] = above(target_low); c[7] = below(target_high);
    c[8] = of_signed(0); c[9] = of_signed(-1);
}
"""


def number_of(target, name):
    """A comparison of an unsigned value with zero would itself be a warning, so it is written only for signed types."""
    if TYPES[target][1] == "0":
        return f"of_unsigned({name})"
    return f"({name} < 0 ? of_signed({name}) : of_unsigned((uintmax_t){name}))"


def comparison():
    """One function for each conversion, which runs the old and the new C and knows the right answer itself."""
    parts = [COMPARISON]
    for source, target in PAIRS:
        (c_source, low, high), (c_target, target_low, target_high) = TYPES[source], TYPES[target]
        name = f"x_{source}_to_{target}"
        parts.append(f"""{c_target} old_{name}({c_source} v);
{c_target} new_{name}({c_source} v);
static void test_{name}(void) {{
    Number c[10], low = of_signed({target_low}), high = of_unsigned({target_high});
    int k, cases = 0, stops = 0;
    candidates(c, of_signed({low}), of_unsigned({high}), low, high);
    for (k = 0; k < 10; k++) {{
        volatile {c_source} v;
        {c_target} before, after;
        int fits = at_most(low, c[k]) && at_most(c[k], high);
        if (!at_most(c[0], c[k]) || !at_most(c[k], c[1])) {{ continue; }}
        v = c[k].negative ? ({c_source})(intmax_t)((uintmax_t)0 - c[k].size) : ({c_source})c[k].size;
        old_stop = new_stop = 0;
        before = old_{name}(v);
        after = new_{name}(v);
        cases++;
        stops += new_stop;
        /* 停止した後の値には意味がないので、収まる値だけを比べる。 */
        if (old_stop != new_stop || new_stop != !fits || (fits && before != after)
            || (fits && !same({number_of(target, 'after')}, c[k]))) {{
            failures++;
            printf("BAD {name} %d\\n", k);
        }}
    }}
    printf("{source} {target} %d %d\\n", cases, stops);
}}
""")
    calls = "\n".join(f"    test_x_{source}_to_{target}();" for source, target in PAIRS)
    sizes = ", ".join(f"(int)sizeof({TYPES[name][0]})" for name in C_INTEGERS)
    shape = " ".join(["%d"] * (len(C_INTEGERS) + 1))
    parts.append(f'int main(void) {{\n    printf("{shape}\\n", CHAR_MIN < 0, {sizes});\n{calls}\n    return failures != 0;\n}}\n')
    return "".join(parts)


def expected_counts(shape):
    """The numbers of values and of stops of every conversion, from nothing but the sizes and the sign of `char`."""
    char_is_signed, *sizes = map(int, shape.split())
    bits = {**{name: int(name[1:]) for name in FIXED}, **{name: 8 * size for name, size in zip(C_INTEGERS, sizes, strict=True)}}

    def limits(name):
        signed = bool(char_is_signed) if name == "c_char" else TYPES[name][1] != "0"
        return (-(2 ** (bits[name] - 1)), 2 ** (bits[name] - 1) - 1) if signed else (0, 2 ** bits[name] - 1)

    counts = {}
    for source, target in PAIRS:
        (low, high), (target_low, target_high) = limits(source), limits(target)
        above = min(target_high + 1, 2**64 - 1)
        values = [low, high, target_low, target_high, target_low - 1, above, target_low + 1, target_high - 1, 0, -1]
        values = [value for value in values if low <= value <= high]
        counts[source, target] = (len(values), sum(not target_low <= value <= target_high for value in values))
    return counts


def check_results(generated, output, configuration, number, mutate=None):
    """Return the numbers of compared values and of stops.

    The stop handler only counts, and the generated C loses the loop after it, so one run can try every value.
    """
    directory = output / f"{number}-results"
    directory.mkdir()
    code = (generated / "freestanding/conversions.c").read_text("utf-8")
    objects = []
    for version, text in (("old", old_form(code)), ("new", mutate(code) if mutate else code)):
        text = re.sub(r"\bx_(\w+_to_\w+)\(", rf"{version}_x_\1(", text).replace("cytlus_trap_handler", f"{version}_handler")
        text, loops = re.subn(re.escape(" for (;;) {}"), "", text)
        require(loops == 1, "the stop does not loop after its handler")
        source = directory / f"{version}.c"
        source.write_text(text, "utf-8", newline="\n")
        result, errors, target = compile_only(configuration, "freestanding", source, directory / version, ())
        require(result["exit"] == 0, f"{configuration} {version}: {errors[:2000]}")
        objects.append(target)
    source, program = directory / "comparison.c", directory / "comparison.exe"
    source.write_text(comparison(), "utf-8", newline="\n")
    command = [*configuration.split(), str(source), *map(str, objects)]
    command += ["/nologo", "/utf-8", f"/Fe{program}", f"/Fo{directory}\\"] if is_msvc(configuration) else ["-o", str(program)]
    build = runner.execute(command, directory / "link", 120)
    require(build["exit"] == 0, f"{configuration}: {bytes.fromhex(build['stderr']).decode('utf-8', 'replace')[:2000]}")
    run = runner.execute([str(program)], directory / "run", 60)
    shape, *shown = bytes.fromhex(run["stdout"]).decode().splitlines() or [""]
    require(run["exit"] == 0 and not run["timed_out"], f"{configuration}: {shown[:20]}")
    counts = {(source, target): (int(compared), int(stops)) for source, target, compared, stops in map(str.split, shown)}
    require(len(shown) == len(PAIRS) and counts == expected_counts(shape), f"{configuration}: a value was not compared")
    compared, stops = map(sum, zip(*counts.values()))
    return compared, stops


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--generated", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cc", action="append")
    parser.add_argument("--jobs", type=int, default=8)
    args = parser.parse_args()
    generated, output = args.generated.resolve(), args.output.resolve()
    output.mkdir(parents=True)
    configurations = with_char_signs(runner.compiler_configurations(args.cc))
    require(len(PAIRS) == 324, "the conversions are not the 324 pairs with a C integer type")

    def check(numbered):
        number, configuration = numbered
        compiled = 0
        if not is_msvc(configuration):
            compiled = sum(check_warnings(generated, output, configuration, profile, number) for profile in runner.PROFILES)
        compared, stops = check_results(generated, output, configuration, number)
        return {"configuration": configuration, "compiled": compiled, "compared": compared, "stops": stops}

    with ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(check, enumerate(configurations)))
    (output / "summary.json").write_text(json.dumps(rows, indent=2) + "\n", "utf-8")
    for row in rows:
        print("PASS {configuration}: {compiled} compilations, {compared} values, {stops} stops".format(**row))


if __name__ == "__main__":
    sys.exit(main())
