"""Compile Cytlus stdin clients, then check raw stdout, stderr and exit status."""

from pathlib import Path
import re

import parse_cases
import read_cases
from stdin_runner import check
from verify_input_runtime import section_header
from generated import build, generate, options, prepare

HERE = Path(__file__).resolve().parent
EXAMPLES = ("echo", "sum", "effects")
HEAP = re.compile(rb"\b(?:malloc|calloc|realloc|aligned_alloc|free)\s*\(")


def programs():
    for mode in read_cases.MODES:
        yield mode, read_cases.source(mode)
    for name in ("read", "read_line"):
        yield name + "_only", """import io;
fn main() -> i32 {
    let mut b: [u8; 2] = [0, 0];
    let std.Result::Ok(value) = io.CALL(&mut b) else { return 4; };
    let std.Option::Some(n) = value else { return 3; };
    return n as i32;
}
""".replace("CALL", name)
    yield "parse_only", """import io;
fn main() -> i32 {
    let a: [u8; 3] = [120, 55, 121];
    let std.Result::Ok(n) = io.parse_u8(&a[1..2]) else { return 1; };
    return n as i32;
}
"""
    yield "parse", parse_cases.source()
    yield "all_inputs", parse_cases.source(both=True)
    for name in EXAMPLES:
        yield name, (HERE / (name + ".cyt")).read_text(encoding="utf-8")


def compile_clients(args):
    clients = {}
    for name, source in programs():
        directory = generate(args, name, source)
        if HEAP.search((directory / "generated.c").read_bytes()):
            raise AssertionError(f"heap allocation in {name}")
        clients[name] = directory
    fault = args.output / "fault"
    fault.mkdir()
    (fault / "fault.h").write_text(section_header(("read", "read_line")), encoding="utf-8")
    clients["fault"] = fault
    return clients


def run_client(name, exe):
    if name in read_cases.MODES:
        read_cases.run(exe, name)
    elif name in ("read_only", "read_line_only"):
        check(exe, b"x\n", code=2 if name == "read_only" else 1)
    elif name == "parse_only":
        check(exe, code=7)
    elif name == "parse":
        parse_cases.run(exe)
    elif name == "all_inputs":
        check(exe, b"ab\n42\r\n", b"3\n2\n" + b"42\n" * 8)
        check(exe, b"ab\n-0", b"3\n2\n" + b"0\nInvalid\n" * 4)
        check(exe, b"x\n", b"2\n-1\n", code=4)
        check(exe, unreadable=True, expected=b"-2\n-2\n", code=4)
    elif name == "echo":
        for data in (b"", "あ\r\nb\0c\n".encode(), "aé漢🙂z".encode()):
            check(exe, data, data)
        check(exe, b"\xe3\x81", code=3)
        check(exe, b"\xff\x80\x80\x80", code=2)
    elif name == "sum":
        check(exe, b"10\r\n -3 \n5", b"12")
        check(exe, b"", b"0")
        check(exe, b"\n", code=2)
    elif name == "effects":
        prompt = b"value? "
        check(exe, b"42\n", prompt + b"rCApFD42", prompt=prompt)
        check(exe, b"x\n", prompt + b"rCAFED", code=3)
        check(exe, b"1234\n", prompt + b"CBA", code=1)
        check(exe, b"", prompt + b"rCA", code=2)
        check(exe, unreadable=True, expected=prompt + b"CBA", code=1)
    else:
        raise AssertionError(name)


def run_config(clients, config):
    checked = []
    for name, directory in clients.items():
        if name == "fault":
            check(build(directory, config, HERE / "test_fault.c",
                        ("CYTLUS_IO_READ", "CYTLUS_IO_READ_LINE")))
        else:
            run_client(name, build(directory, config))
        checked.append(name)
    print("PASS", *config, *checked, flush=True)
    return checked


def main():
    args = options(__doc__).parse_args()
    prepare(args)
    clients = compile_clients(args)
    for config in args.configs:
        run_config(clients, config)


if __name__ == "__main__":
    main()
