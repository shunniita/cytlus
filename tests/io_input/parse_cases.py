"""Feed the independent integer corpus through all eight public parsers."""

from string import Template

import int_reference as ref
from stdin_runner import check


READ_TO_EOF = r'''    let mut n: i64 = 0;
    while (n < 128) {
        let std.Result::Ok(result) = io.read(&mut buf[n..128]) else { return 1; };
        let std.Option::Some(size) = result else { break; };
        n = n + size;
    }
'''

READ_BOTH = r'''    let first = count(io.read(&mut buf));
    let n = count(io.read_line(&mut buf));
    if first < 0 || n < 0 { return 4; }
'''

REPORT = r'''fn count(result: std.Result<std.Option<i64>, io.ReadError>) -> i64 {
    let n = match (result) {
        std.Result::Ok(std.Option::Some(size)) => size,
        std.Result::Ok(std.Option::None()) => -1i64,
        std.Result::Err(_) => -2i64,
    };
    io.printf("%d\n", n);
    return n;
}

'''


def source(*, both=False):
    steps = []
    for target in ref.BOUNDS:
        steps.append(f'''    match (io.parse_{target}(&buf[0..n])) {{
        std.Result::Ok(value) => io.print(value),
        std.Result::Err(io.ParseIntError::Invalid()) => io.print("Invalid"),
        std.Result::Err(io.ParseIntError::OutOfRange()) => io.print("OutOfRange"),
    }};
    io.print("\\n");
    if !unchanged(&buf, &original) {{ return 3; }}''')
    template = Template(r'''import io;

$report
fn unchanged(a: &[u8], b: &[u8]) -> bool {
    let mut i: i64 = 0;
    while (i < a.len) {
        if a[i] != b[i] { return false; }
        i = i + 1;
    }
    return true;
}

fn main() -> i32 {
    let mut buf: [u8; 128] = [$zeroes];
$reader
    let original = buf;
$parsers
    return 0;
}
''')
    return template.substitute(zeroes=", ".join(["0"] * 128), report=REPORT if both else "",
                               reader=READ_BOTH if both else READ_TO_EOF, parsers="\n".join(steps))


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
