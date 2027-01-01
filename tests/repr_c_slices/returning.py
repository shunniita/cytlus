#!/usr/bin/env python3
"""Check with a struct slice that a stop handler that returns never lets the exported call continue.

python3 tests/repr_c_slices/returning.py --generated DIRECTORY --output NEW [--cc "gcc -std=c99 -O2" ...]

DIRECTORY holds freestanding.c and freestanding.h of the suite `minimal`.
"""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent


def load(path):
    spec = importlib.util.spec_from_file_location(f"{path.parent.name}_{path.stem}", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


returning = load(HERE.parent / "export_buffers/returning.py")
returning.runtime = load(HERE / "runtime.py").exports
returning.runner = returning.runtime.runner

if __name__ == "__main__":
    sys.exit(returning.main())
