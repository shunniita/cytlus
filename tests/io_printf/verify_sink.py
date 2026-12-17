"""Compile each independent combination of the printf sink fragments."""

import os
import subprocess
import tempfile
from itertools import product
from pathlib import Path

DRIVER = Path(__file__).with_name("test_runtime_sink.c").resolve()
RUNTIME = DRIVER.parents[2] / "src/codegen/io_runtime.c"
STRICT = ["-Wall", "-Wextra", "-Wpedantic", "-Wunused", "-Werror"]


def sink_header(names=("core", "put", "pad", "stream")):
    source = RUNTIME.read_text(encoding="utf-8")
    sections = []
    for name in names:
        start = f"#ifdef CYTLUS_IO_FORMAT_{name.upper()}\n/* cytlus-io:begin format_{name} */"
        end = f"/* cytlus-io:end format_{name} */\n#endif"
        first = source.index(start)
        sections.append(source[first:source.index(end, first) + len(end)])
    return "\n".join(sections) + "\n"


def verify(directory):
    (directory / "sink.h").write_text(sink_header(), encoding="utf-8")
    exe = directory / ("sink.exe" if os.name == "nt" else "sink")
    count = 0
    for cc, std, opt in product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("O0", "O2")):
        for put, pad, stream in product((False, True), repeat=3):
            flags = ["-DCYTLUS_IO_FORMAT_CORE"]
            if put:
                flags.append("-DCYTLUS_IO_FORMAT_PUT")
            if pad:
                flags.append("-DCYTLUS_IO_FORMAT_PAD")
            if stream:
                flags.extend(["-DCYTLUS_IO_FORMAT_STREAM", "-DCYTLUS_IO_TEST_MOCK"])
            command = [cc, f"-std={std}", f"-{opt}", *STRICT, *flags, "-I", directory, DRIVER, "-o", exe]
            print(subprocess.list2cmdline(command), flush=True)
            subprocess.run(command, cwd=directory, check=True, timeout=60)
            subprocess.run([exe], cwd=directory, check=True, timeout=10)
            count += 1
    print(f"PASS {count} sink builds and runs")


if __name__ == "__main__":
    root = Path.home() / "AI-Temp" / "work" if os.name == "nt" else None
    if root:
        root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="io-printf-sink-", dir=root) as tmp:
        verify(Path(tmp))
