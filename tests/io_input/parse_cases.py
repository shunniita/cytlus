"""Feed the independent integer corpus through all eight public parsers."""

import int_reference as ref
from stdin_runner import check


def source():
    steps = []
    for target in ref.BOUNDS:
        steps.append(f'''    match (io.parse_{target}(&buf[0..n])) {{
        std.Result::Ok(value) => io.print(value),
        std.Result::Err(io.ParseIntError::Invalid()) => io.print("Invalid"),
        std.Result::Err(io.ParseIntError::OutOfRange()) => io.print("OutOfRange"),
    }};
    io.print("\\n");
    if !unchanged(&buf, &original) {{ return 3; }}''')
    return r'''import io;

fn unchanged(a: &[u8], b: &[u8]) -> bool {
    let mut i: i64 = 0;
    while (i < a.len) {
        if a[i] != b[i] { return false; }
        i = i + 1;
    }
    return true;
}

fn main() -> i32 {
    let mut buf: [u8; 128] = [ZEROES];
    let mut n: i64 = 0;
    while (n < 128) {
        let std.Result::Ok(result) = io.read(&mut buf[n..128]) else { return 1; };
        let std.Option::Some(size) = result else { break; };
        n = n + size;
    }
    let original = buf;
'''.replace("ZEROES", ", ".join(["0"] * 128)) + "\n".join(steps) + "\n    return 0;\n}\n"


def run(exe):
    cases = list(ref.cases())
    if len(cases) != 312 or len(ref.BOUNDS) != 8:
        raise AssertionError("incomplete integer reference corpus")
    for data in dict.fromkeys(case.data for case in cases):
        if len(data) >= 128:
            raise AssertionError("input too long for probe")
        lines = []
        for target in ref.BOUNDS:
            kind, value = ref.parse(target, data)
            lines.append(str(value) if kind == "Ok" else kind)
        check(exe, data, ("\n".join(lines) + "\n").encode("ascii"))
