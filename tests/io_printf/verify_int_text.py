"""Check the standalone integer and text fragments against the JSONL oracle."""

from collections import Counter
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from generated import build, runtime_configs
from verify_sink import sink_header

DRIVER = Path(__file__).with_name("test_runtime_int_text.c").resolve()
CHAR_DRIVER = DRIVER.with_name("test_runtime_char.c")
FLAGS = {"-": 1, "+": 2, " ": 4, "#": 8, "0": 16}


def driver_input(row):
    flags, width, precision, conversion = re.fullmatch(
        r"%([-+ #0]*)([1-9]\d*)?(?:\.(\d*))?([diuxXosc])", row["format"]
    ).groups()
    bits = sum(FLAGS[f] for f in set(flags))
    precision = -1 if precision is None else int(precision or 0)
    value = (row["value_hex"] or "-") if conversion == "s" else row["value"]
    return f"{bits} {width or 0} {precision} {conversion} {value}\n".encode("ascii")


def reference_rows():
    output = subprocess.run([sys.executable, "-B", DRIVER.with_name("int_text_reference.py")],
                            stdout=subprocess.PIPE, check=True)
    rows = {"int": [], "text": []}
    for line in output.stdout.splitlines():
        row = json.loads(line)
        rows["text" if row["type"] == "str" else "int"].append(row)
    counts = {section: len(items) for section, items in rows.items()}
    if counts != {"int": 81984, "text": 1176}:
        raise ValueError(f"incomplete reference matrix: {counts}")

    rows["int"].extend([
        {"format": "%#04095x", "value": 42, "expected_hex": (b"0x" + b"0" * 4091 + b"2a").hex()},
        {"format": "%+.4095d", "value": 1, "expected_hex": (b"+" + b"0" * 4094 + b"1").hex()},
    ])
    rows["text"].append({"format": "%-4095.2s", "value_hex": "00e697a5",
                         "expected_hex": (b"\0" + b" " * 4094).hex()})
    rows["char"] = char_rows()
    return rows


def char_rows():
    # Width counts bytes and a wider character is never cut.
    cases = [(cp, width, False)
             for cp in (0, 0x7F, 0x80, 0x7FF, 0x800, 0xFFFF, 0x10000, 0x10FFFF)
             for width in (0, 1, 2, 5)]
    cases += [(cp, width, True) for cp in (0, 0x41, 0x3042, 0x10FFFF) for width in (1, 2, 3, 5)]
    cases.append((0x41, 4095, True))
    rows = []
    for cp, width, left in cases:
        text = chr(cp).encode()
        pad = b" " * max(0, width - len(text))
        rows.append({"format": f"%{'-' if left else ''}{width or ''}c", "value": cp,
                     "expected_hex": (text + pad if left else pad + text).hex()})
    return rows


def verify(directory, configs=None):
    counts = Counter()
    if configs is None:
        configs = runtime_configs()
    for section, rows in reference_rows().items():
        names = ("core", "put", "pad", "text", "char") if section == "char" else ("core", "put", "pad", section)
        extra = ("encode_utf8",) if section == "char" else ()
        (directory / "format.h").write_text(sink_header(names, extra), encoding="utf-8")
        data = b"".join(map(driver_input, rows))
        defines = [f"CYTLUS_IO_FORMAT_{name.upper()}" for name in names] + [f"CYTLUS_IO_{n.upper()}" for n in extra]
        for config in configs:
            exe = build(directory, config, CHAR_DRIVER if section == "char" else DRIVER, defines)
            result = subprocess.run([exe], cwd=directory, input=data, stdout=subprocess.PIPE,
                                    check=True, timeout=60)
            for row, actual in zip(rows, result.stdout.splitlines(), strict=True):
                if actual != row["expected_hex"].encode("ascii"):
                    raise AssertionError(f"{row}: got {actual!r}")
            print(f"PASS {section} {exe.name}: {len(rows)} cases", flush=True)
            counts[config] += len(rows)
    return counts


if __name__ == "__main__":
    root = Path.home() / "AI-Temp" / "work" if os.name == "nt" else None
    if root:
        root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="io-printf-int-text-", dir=root) as tmp:
        verify(Path(tmp))
