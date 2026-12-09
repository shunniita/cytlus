"""Run repr(C) reference effects, layout, and dependency checks across C profiles."""

import argparse
from pathlib import Path
import re
import sys

from run_abi import HERE, PROFILES, generate, run, run_matrix, save, start_run

CASES = {
    "read": (0, b"1 11 1 -12 11 1 -12 0 11 1 -12 11 1 -12 1 21 0 22 21 0 22 "
                b"1 21 0 22 21 0 22 0 11 1 -12 21 0 22 3 21 0 22 11 1 -12 -9 => 0\n"),
    "write": (1, b"=> 0\n"),
    "index-none": (2, b"10 20 => -1\n"),
    "bounds": (3, b"10 20 "),
    "last-none": (4, b"10 20 30 => -1\n"),
    "order": (5, b"10 20 30 35 40 2 31 45 43 => 45\n"),
}
STOP_EXIT = {"hosted": 43, "freestanding": 42}
STOP_SYMBOL = {"hosted": b"abort", "freestanding": b"cytlus_trap_handler"}
FOREIGN_SYMBOLS = {b"record", b"read_pair", b"read_segment", b"nudge", b"adjust",
                   b"read_index", b"set_index"}
LAYOUT = HERE / "layout.c"
VENDOR = HERE / "vendor.c"
HEADER = HERE / "vendor.h"
EXE = ".exe" if sys.platform == "win32" else ""


def check_headers(sources, profile, folder):
    headers = {
        source.name: re.findall(r"(?m)^[ \t]*#[ \t]*include\b[ \t]*(.*)$",
                                source.read_text(encoding="utf-8"))
        for source in sources
    }
    save(folder / "headers.json", headers)
    if profile == "freestanding":
        for source, includes in headers.items():
            if sorted(includes) != ["<stdbool.h>", "<stdint.h>"]:
                raise ValueError(f"{source}: unexpected freestanding includes: {includes}")


def check_dependencies(cc, nm, reference, value, profile, folder):
    dependencies = {}
    objects = {"reference": folder / "reference.o", "value": folder / "value.o"}
    for name, source in [("reference", reference), ("value", value)]:
        obj = objects[name]
        # A stack guard can appear just because the reference case takes a local's address.
        run([*cc, "-fno-stack-protector", "-c", source, "-o", obj], folder, name + "-obj")
        result = run([nm, "-u", obj], folder, name + "-nm")
        if result.stderr:
            raise ValueError(f"{name}: unexpected nm stderr: {result.stderr!r}")
        dependencies[name] = {line.split()[-1] for line in result.stdout.splitlines() if line.strip()}

    extra = dependencies["reference"] - dependencies["value"]
    missing = dependencies["value"] - dependencies["reference"]
    if extra or missing:
        raise ValueError(f"reference/value undefined symbols differ: extra={sorted(extra)}, "
                         f"missing={sorted(missing)}")
    observed = {symbol.lstrip(b"_") for symbol in dependencies["reference"]}
    if absent := (FOREIGN_SYMBOLS | {STOP_SYMBOL[profile]}) - observed:
        raise ValueError(f"undefined symbols missing from both objects: {sorted(absent)}")
    return objects["reference"]


def check_effects(cc, program, profile, folder):
    vendor = folder / "vendor.o"
    exe = folder / ("effects" + EXE)
    run([*cc, "-c", VENDOR, "-o", vendor], folder, "vendor-obj")
    run([*cc, program, vendor, "-o", exe], folder, "effects-link")
    for name, (mode, expected_stdout) in CASES.items():
        expected_exit = STOP_EXIT[profile] if name == "bounds" else 0
        result = run([exe, mode], folder, name, expected_exit=expected_exit)
        if result.stdout.replace(b"\r\n", b"\n") != expected_stdout or result.stderr:
            raise ValueError(f"{name}: expected stdout {expected_stdout!r}, "
                             f"got {result.stdout!r}, stderr={result.stderr!r}")


def check_layout(cc, types, header_dir, folder, label, expected_exit=0, expected_stderr=b""):
    exe = folder / (label + EXE)
    run([*cc, "-I", types.parent, "-I", header_dir, LAYOUT, "-o", exe],
        folder, label + "-build")
    result = run([exe], folder, label, expected_exit=expected_exit)
    if result.stdout or result.stderr.replace(b"\r\n", b"\n") != expected_stderr:
        raise ValueError(f"{label}: expected stderr {expected_stderr!r}, "
                         f"got stdout={result.stdout!r}, stderr={result.stderr!r}")


def check_layout_control(cc, types, folder):
    control = folder / "swap"
    control.mkdir()
    header = HEADER.read_text(encoding="utf-8")
    original = "    bool ready;\n    int16_t y;"
    if header.count(original) != 1:
        raise ValueError("layout control: expected the original Point field order")
    (control / HEADER.name).write_text(header.replace(original, "    int16_t y;\n    bool ready;"),
                                       encoding="utf-8")
    lines = LAYOUT.read_text(encoding="utf-8").splitlines()
    line = lines.index("    SAME_OFF(Point, ready);") + 1
    check_layout(cc, types, control, folder, "layout-swap", line % 250 + 1,
                 b"layout mismatch: offsetof(Point, ready) == offsetof(struct M_Point, ready)\n")
    check_layout(cc, types, HERE, folder, "layout-restored")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    cli = parser.parse_args().compiler.resolve(strict=True)
    effects, value, shapes = (HERE / name for name in ("effects.cyt", "value.cyt", "shapes.cyt"))
    root = start_run("fx", cli, [Path(__file__).resolve(), effects, value, shapes, VENDOR, HEADER, LAYOUT])
    generated = {}
    for profile in PROFILES:
        folder = root / profile[0]
        folder.mkdir()
        generated[profile] = (
            generate(cli, effects, folder, profile, "reference"),
            generate(cli, value, folder, profile, "value"),
            generate(cli, shapes, folder, profile, "layout_generated"),
        )

    def check(cc, flags, profile, nm, folder):
        reference, value_control, types = generated[profile]
        profile_cc = (*cc, *flags)
        check_headers((reference, value_control, types), profile, folder)
        program = check_dependencies(profile_cc, nm, reference, value_control, profile, folder)
        check_effects(cc, program, profile, folder)
        check_layout(profile_cc, types, HERE, folder, "layout")
        if folder.name == "h-gcc-c99-O0":
            check_layout_control(profile_cc, types, folder)

    passed, status = run_matrix(root, PROFILES, check, with_symbols=True)
    print(f"Completed configurations: {passed} x {len(CASES)} runtime cases, "
          f"{passed} layouts, {passed} symbol comparisons, {passed} include observations")
    return status


if __name__ == "__main__":
    sys.exit(main())
