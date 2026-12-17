"""Generate stdin probes and expected byte transcripts independently of generated C."""

from verify_input_runtime import Model, render
from stdin_runner import check


def source(mode):
    call = {
        "lines": "io.read_line(&mut b[1..4])",
        "bytes": "io.read(&mut b[1..4])",
        "mixed": "if raw { io.read(&mut b[1..4]) } else { io.read_line(&mut b[1..4]) }",
    }[mode]
    toggle = "let mut raw = true;" if mode == "mixed" else ""
    step = "raw = !raw;" if mode == "mixed" else ""
    return r'''import io;
fn main() -> i32 {
    let mut b: [u8; 5] = [17, 99, 99, 99, 71];
    let std.Result::Err(io.ReadError::EmptyBuffer()) = io.read(&mut b[1..1]) else { return 1; };
    let std.Result::Err(io.ReadError::EmptyBuffer()) = io.read_line(&mut b[1..1]) else { return 2; };
    let mut eof = 0;
    TOGGLE
    while (eof < 2) {
        b[1] = 99;
        b[2] = 99;
        b[3] = 99;
        let result = CALL;
        STEP
        if b[0] != 17 || b[4] != 71 { return 3; }
        let n = match (result) {
            std.Result::Ok(std.Option::Some(count)) => count,
            std.Result::Ok(std.Option::None()) => -5i64,
            std.Result::Err(io.ReadError::Read()) => -7i64,
            std.Result::Err(io.ReadError::LineTooLong()) => -8i64,
            std.Result::Err(io.ReadError::EmptyBuffer()) => -6i64,
        };
        if n == -7 { io.print("read error\n"); return 0; }
        if n == -8 { io.print("code 8\n"); continue; }
        if n == -6 { return 4; }
        let mut used: i64 = 0;
        if n == -5 {
            io.print("code 5\n");
            eof = eof + 1;
        } else {
            io.printf("ok %d", n);
            while (used < n) {
                io.printf(" %02X", b[used + 1]);
                used = used + 1;
            }
            io.print("\n");
        }
        while (used < 3) {
            if b[used + 1] != 99 { return 5; }
            used = used + 1;
        }
    }
    return 0;
}
'''.replace("TOGGLE", toggle).replace("CALL", call).replace("STEP", step)


def expected(mode, data):
    model = Model(data)
    result = []
    eofs = 0
    while eofs < 2:
        raw = mode == "bytes" or (mode == "mixed" and len(result) % 2 == 0)
        status, chunk = model.read(3) if raw else model.read_line(3)
        result.append(render("", status, chunk) + "\n")
        eofs += status == 5
    return "".join(result).encode("ascii")


INPUTS = (b"", b"\n\r\n", b"abc\r\n", b"abcd\r\nx\n", b"abcd", b"ab\r",
          b"abc\r", b"a\r\r\n", b"ab\rc\n", b"a\r\nb\nc", b"abc\r\nx",
          b"\x1a\x00\xff\xfe\x80\n\x1a", "aあ\n".encode(), b"abc\nxyz")
MODES = ("lines", "bytes", "mixed")


def run(exe, mode):
    for data in INPUTS:
        check(exe, data, expected(mode, data))
    if mode == "lines":
        # Split a CRLF across the Windows 4096-byte refill boundary.
        for n in (4095, 4096):
            data = b"x" * n + b"\r\ny\n"
            check(exe, data, b"code 8\nok 1 79\ncode 5\ncode 5\n")
    check(exe, unreadable=True, expected=b"read error\n")
