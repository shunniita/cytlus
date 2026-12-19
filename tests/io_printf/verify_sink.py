"""Compile each independent combination of the printf sink fragments."""

from collections import Counter
import os
import subprocess
import tempfile
from itertools import product
from pathlib import Path

from generated import build, runtime_configs

DRIVER = Path(__file__).with_name("test_runtime_sink.c").resolve()
RUNTIME = DRIVER.parents[2] / "src/codegen/io_runtime.c"


def sink_header(names=("core", "put", "pad", "stream"), extra=()):
    """`extra` lists complete section names outside the format_ family, placed first."""
    source = RUNTIME.read_text(encoding="utf-8")
    sections = []
    for full in (*extra, *(f"format_{name}" for name in names)):
        start = f"#ifdef CYTLUS_IO_{full.upper()}\n/* cytlus-io:begin {full} */"
        end = f"/* cytlus-io:end {full} */\n#endif"
        first = source.index(start)
        sections.append(source[first:source.index(end, first) + len(end)])
    return "\n".join(sections) + "\n"


def verify(directory, configs=None):
    counts = Counter()
    if configs is None:
        configs = runtime_configs()
    (directory / "sink.h").write_text(sink_header(), encoding="utf-8")
    for config in configs:
        for put, pad, stream in product((False, True), repeat=3):
            flags = ["CYTLUS_IO_FORMAT_CORE"]
            if put:
                flags.append("CYTLUS_IO_FORMAT_PUT")
            if pad:
                flags.append("CYTLUS_IO_FORMAT_PAD")
            if stream:
                flags.extend(["CYTLUS_IO_FORMAT_STREAM", "CYTLUS_IO_TEST_MOCK"])
            exe = build(directory, config, DRIVER, flags)
            subprocess.run([exe], cwd=directory, check=True, timeout=10)
            counts[config] += 1
    print(f"PASS {sum(counts.values())} sink builds and runs")
    return counts


if __name__ == "__main__":
    root = Path.home() / "AI-Temp" / "work" if os.name == "nt" else None
    if root:
        root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="io-printf-sink-", dir=root) as tmp:
        verify(Path(tmp))
