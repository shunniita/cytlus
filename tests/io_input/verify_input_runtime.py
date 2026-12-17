"""Build the stdin runtime fragments with C drivers and compare them with a Python model."""

import argparse
from collections import Counter
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.append(str(Path(__file__).resolve().parents[1] / "io_printf"))
from generated import build  # noqa: E402
import matrix  # noqa: E402

HERE = Path(__file__).resolve().parent
RUNTIME = HERE.parents[1] / "src/codegen/io_runtime.c"
INPUT_DRIVER = HERE / "test_runtime_input.c"
PARSE_DRIVER = HERE / "test_runtime_parse.c"

READ_COMBOS = (
    ("read_byte", "read"),
    ("read_byte", "peek_byte", "read_line"),
    ("read_byte", "peek_byte", "read", "read_line"),
)
PARSE_COMBOS = (
    ("parse_digits", "parse_signed"),
    ("parse_digits", "parse_unsigned"),
    ("parse_digits", "parse_signed", "parse_unsigned"),
)
ALL_READ = READ_COMBOS[-1]
ALL_PARSE = PARSE_COMBOS[-1]

CASES = (
    b"",
    b"abc",
    b"abc\n",
    b"\n\r\n",
    b"abc\r\n",
    b"abcd\r\nx\n",
    b"abcd",
    b"a\rb\n",
    b"ab\r",
    b"a\r\r\n",
    b"\r",
    b"\x1a\x00\r\xff\xfe\n\x1a",
    "あ\r\nb\0c\n".encode(),
    b"x" * 5000 + b"\r\ny\n",
)
CAPS = (1, 2, 3, 4, 16, 4096)


def section_header(names):
    source = RUNTIME.read_text(encoding="utf-8")
    parts = []
    for name in names:
        start = f"#ifdef CYTLUS_IO_{name.upper()}\n/* cytlus-io:begin {name} */"
        end = f"/* cytlus-io:end {name} */\n#endif"
        first = source.index(start)
        parts.append(source[first:source.index(end, first) + len(end)])
    return "\n".join(parts) + "\n"


class Model:
    """The requirements' reading rules, written independently of the C code."""

    def __init__(self, data):
        self.data = data
        self.pos = 0

    def read(self, cap):
        if cap == 0:
            return 6, b""
        if self.pos == len(self.data):
            return 5, b""
        end = min(self.pos + cap, len(self.data))
        newline = self.data.find(b"\n", self.pos, end)
        if newline >= 0:
            end = newline + 1
        chunk = self.data[self.pos:end]
        self.pos = end
        return 0, chunk

    def read_line(self, cap):
        if cap == 0:
            return 6, b""
        if self.pos == len(self.data):
            return 5, b""
        newline = self.data.find(b"\n", self.pos)
        if newline < 0:
            body, self.pos = self.data[self.pos:], len(self.data)
        else:
            body, self.pos = self.data[self.pos:newline], newline + 1
            if body.endswith(b"\r"):
                body = body[:-1]
        return (8, b"") if len(body) > cap else (0, body)


def render(tag, status, chunk):
    if status == 0:
        return f"{tag}ok {len(chunk)}" + "".join(f" {b:02X}" for b in chunk)
    return f"{tag}code {status}"


def expected(mode, data, cap):
    model = Model(data)
    lines = []
    if mode == "empty":
        lines += ["null 6 6", render("B ", *model.read(0)), render("L ", *model.read_line(0))]
        mode, tag = "lines", "L "
    else:
        tag = ""
    if mode in ("bytes", "lines"):
        eofs = 0
        while eofs < 2:
            status, chunk = model.read(cap) if mode == "bytes" else model.read_line(cap)
            lines.append(render(tag, status, chunk))
            eofs += status == 5
    elif mode == "mixed":
        eofs, rounds = 0, 0
        while rounds < 1000 and eofs < 2:
            status, chunk = model.read(cap) if rounds % 2 == 0 else model.read_line(cap)
            lines.append(render("B " if rounds % 2 == 0 else "L ", status, chunk))
            eofs += status == 5
            rounds += 1
    return "".join(line + "\n" for line in lines).encode()


def self_check():
    def lines(data, cap):
        model, out = Model(data), []
        while True:
            status, chunk = model.read_line(cap)
            out.append((status, chunk))
            if status == 5:
                return out
    assert lines(b"\n\r\n", 3) == [(0, b""), (0, b""), (5, b"")]
    assert lines(b"abc\r\n", 3) == [(0, b"abc"), (5, b"")]
    assert lines(b"abcd\r\nx\n", 3) == [(8, b""), (0, b"x"), (5, b"")]
    assert lines(b"abcd", 3) == [(8, b""), (5, b"")]


def run(exe, args, data):
    result = subprocess.run([str(exe), *args], input=data, capture_output=True, timeout=30)
    return result.returncode, result.stdout.replace(b"\r\n", b"\n")


def run_unreadable(exe, directory):
    if os.name == "nt":
        target = directory / "write-only.bin"
        with open(target, "wb") as stdin:
            result = subprocess.run([str(exe), "bytes", "4"], stdin=stdin, capture_output=True, timeout=30)
    else:
        script = 'exec 0<&-; exec "$0" "$@"'
        result = subprocess.run(["sh", "-c", script, str(exe), "bytes", "4"], capture_output=True, timeout=30)
    return result.returncode, result.stdout.replace(b"\r\n", b"\n")


def verify_reads(directory, config, counts):
    for combo in READ_COMBOS:
        sub = directory / ("read-" + "-".join(combo))
        sub.mkdir(exist_ok=True)
        (sub / "input.h").write_text(section_header(combo), encoding="utf-8")
        exe = build(sub, config, INPUT_DRIVER, [f"CYTLUS_IO_{name.upper()}" for name in combo])
        counts["builds"] += 1
        if combo != ALL_READ:
            continue
        for mode in ("bytes", "lines", "mixed", "empty"):
            for data in CASES:
                for cap in CAPS:
                    got = run(exe, [mode, str(cap)], data)
                    want = (0, expected(mode, data, cap))
                    if got != want:
                        raise AssertionError((config, mode, cap, data[:40], got, want))
                    counts["runs"] += 1
        code, out = run_unreadable(exe, sub)
        if (code, out) != (0, b"code 7\n"):
            raise AssertionError((config, "unreadable stdin", code, out))
        counts["runs"] += 1


def verify_parse(directory, config, counts, cases):
    for combo in PARSE_COMBOS:
        sub = directory / ("parse-" + "-".join(combo))
        sub.mkdir(exist_ok=True)
        (sub / "parse.h").write_text(section_header(combo), encoding="utf-8")
        exe = build(sub, config, PARSE_DRIVER, [f"CYTLUS_IO_{name.upper()}" for name in combo])
        counts["builds"] += 1
        if combo != ALL_PARSE:
            continue
        lines = "".join(f"{kind} {data.hex() or '-'}\n" for kind, data, _ in cases).encode()
        code, out = run(exe, [], lines)
        want = "".join(line + "\n" for _, _, line in cases).encode()
        if code != 0 or out != want:
            got_lines, want_lines = out.decode().splitlines(), want.decode().splitlines()
            bad = next((i for i, pair in enumerate(zip(got_lines, want_lines)) if pair[0] != pair[1]), None)
            raise AssertionError((config, code, bad, cases[bad] if bad is not None else len(got_lines)))
        counts["runs"] += len(cases)


def parse_cases():
    from int_reference import cases
    lines = {"Invalid": "invalid", "OutOfRange": "range"}
    return [(case.target, case.data, f"ok {case.value}" if case.kind == "Ok" else lines[case.kind])
            for case in cases()]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--quick", action="store_true", help="gcc c11 O0 only")
    parser.add_argument("--skip-parse", action="store_true")
    args = parser.parse_args()
    self_check()
    configs = [("gcc", "c11", "O0")] if args.quick else matrix.configurations()
    cases = None if args.skip_parse else parse_cases()
    root = Path.home() / "AI-Temp" / "work" if os.name == "nt" else None
    if root:
        root.mkdir(parents=True, exist_ok=True)
    counts = Counter()
    with tempfile.TemporaryDirectory(prefix="io-input-runtime-", dir=root) as tmp:
        for config in configs:
            directory = Path(tmp) / "-".join(config)
            directory.mkdir()
            verify_reads(directory, config, counts)
            if cases is not None:
                verify_parse(directory, config, counts, cases)
    print(f"PASS {len(configs)} configurations, {counts['builds']} builds, {counts['runs']} runs")


if __name__ == "__main__":
    main()
