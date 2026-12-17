"""Check both generated formatting APIs against every task 1.3 row."""

from collections import Counter
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time

from generated import build, generate, options, prepare

HERE = Path(__file__).resolve().parent
CAPACITY = 4608
COUNTS = {**{f"i{w}": 13440 for w in (8, 16, 32, 64)},
          **{f"u{w}": 7056 for w in (8, 16, 32, 64)},
          "str": 1176, "f32": 7194, "f64": 7590}
PRELUDE = """import io;
extern "C" fn decode32(bits: u32) -> f32;
extern "C" fn decode64(bits: u64) -> f64;
extern "C" fn capture(data: &[u8], #[length_of(data)] length: i64);
"""


def reference(directory):
    values = directory / "values.jsonl"
    with values.open("wb") as stream:
        subprocess.run([sys.executable, "-B", HERE / "float_reference.py", "values"],
                       stdout=stream, check=True)
    cmd = [sys.executable, "-B", HERE / "int_text_reference.py", "--float-values", values]
    result = subprocess.run(cmd, stdout=subprocess.PIPE, check=True)
    rows = [json.loads(line) for line in result.stdout.splitlines()]
    counts = Counter(row["type"] for row in rows)
    if counts != COUNTS:
        raise AssertionError(("incomplete reference", counts))
    return rows


def argument(row):
    kind = row["type"]
    if kind == "str":
        text = bytes.fromhex(row["value_hex"]).decode()
        return json.dumps(text, ensure_ascii=False).replace(r"\u0000", r"\0")
    if kind.startswith("f"):
        width = kind[1:]
        return f'decode{width}({int(row["bits_hex"], 16)}u{width})'
    return str(row["value"]) + kind


def batches(formats, sizes):
    batch = []
    used = 0
    for fmt, size in zip(formats, sizes, strict=True):
        if len(batch) == 48 or used + size > CAPACITY:
            yield batch
            batch, used = [], 0
        batch.append(fmt)
        used += size
    yield batch


def function(kind, examples):
    formats = [row["format"] for row in examples[0]]
    for rows in examples:
        if [row["format"] for row in rows] != formats:
            raise AssertionError(("different format order", kind))
    sizes = [max(len(r["expected_hex"]) // 2 for r in column) + 1
             for column in zip(*examples, strict=True)]
    yield f"fn test{kind}(x: {kind}, buf: &mut [u8]) -> i32 {{"
    for i, batch in enumerate(batches(formats, sizes)):
        fmt = "".join(spec + r"\n" for spec in batch)
        args = f'"{fmt}", ' + ", ".join(["x"] * len(batch))
        yield f"""    if match (io.printf({args})) {{
        std.Result::Ok(_) => false, std.Result::Err(_) => true
    }} {{ return 1; }}
    let n{i} = match (io.sprintf(&mut buf, {args})) {{
        std.Result::Ok(count) => count, std.Result::Err(_) => -1i64
    }};
    if n{i} < 0 {{ return 2; }}
    capture(&buf[0..n{i}]);"""
    yield "    return 0;\n}"


def program(rows):
    # Each value repeats the same format sequence. Keep duplicate bit patterns.
    groups = {}
    for row in rows:
        examples = groups.setdefault(row["type"], [])
        if not examples or row["format"] == examples[0][0]["format"]:
            examples.append([])
        examples[-1].append(row)
    parts = [PRELUDE]
    calls = []
    for kind, examples in groups.items():
        parts.extend(function(kind, examples))
        for example in examples:
            value, = {argument(row) for row in example}
            calls.append(f"    if test{kind}({value}, &mut buf) != 0 {{ return 3; }}")
    parts.append("#[export] fn exercise() -> i32 {")
    parts.append(f"    let mut buf: [u8; {CAPACITY}] = {[0] * CAPACITY};")
    parts.append(r'''    if match (io.printf("A%%\0%d\n", 7)) {
        std.Result::Ok(_) => false, std.Result::Err(_) => true
    } { return 4; }
    let n = match (io.sprintf(&mut buf, "A%%\0%d\n", 7)) {
        std.Result::Ok(count) => count, std.Result::Err(_) => -1i64
    };
    if n != 5 { return 5; }
    capture(&buf[0..n]);''')
    return "\n".join([*parts, *calls, "    return 0;\n}"])


def compare(rows, stream, data, expected):
    if data == expected:
        return
    if not data.startswith(b"A%\0" b"7\n"):
        raise AssertionError((stream, "literal prefix", data[:5]))
    for number, (row, actual) in enumerate(zip(rows, data[5:].split(b"\n")), 1):
        if actual != bytes.fromhex(row["expected_hex"]):
            raise AssertionError((stream, number, row, actual))
    raise AssertionError((stream, "missing or extra bytes", len(data), len(expected)))


def verify(args):
    counts = Counter()
    rows = reference(args.output)
    expected = b"A%\0" b"7\n" + b"".join(bytes.fromhex(row["expected_hex"]) + b"\n" for row in rows)
    print("Expected bytes SHA-256:", hashlib.sha256(expected).hexdigest(), flush=True)
    directory = generate(args, "formats", program(rows))
    shutil.copyfile(HERE / "test_generated_formats.c", directory / "driver.c")
    for config in args.configs:
        exe = build(directory, config, "driver.c")
        for locale in [None, *args.locale]:
            cmd = [exe, locale] if locale else [exe]
            (directory / "buffer.bin").unlink(missing_ok=True)
            result = subprocess.run(cmd, cwd=directory, capture_output=True, timeout=120)
            if result.returncode or result.stderr:
                raise AssertionError((cmd, result.returncode, result.stderr))
            buffer = (directory / "buffer.bin").read_bytes()
            compare(rows, "printf", result.stdout, expected)
            compare(rows, "sprintf", buffer, expected)
            counts[config, locale or "C"] += len(rows)
            print(f"PASS {exe.name} locale={locale or 'C'} {len(rows)} pairs, "
                  f"plus literal, {len(buffer)} bytes per API", flush=True)
    return counts


if __name__ == "__main__":
    parser = options(__doc__)
    parser.add_argument("--locale", action="append", default=[], help="also require a comma decimal point")
    args = parser.parse_args()
    start = time.monotonic()
    prepare(args)
    verify(args)
    print(f"Elapsed {time.monotonic() - start:.2f}s")
