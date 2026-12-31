#!/usr/bin/env python3
"""Run every export-buffers fixture in every requested C configuration, planned and counted as for owned arrays.

python3 tests/export_buffers/matrix.py --generated RUN_ROOT --output NEW --cc "gcc -std=c99 -O2" ...

RUN_ROOT is the CYTLUS_EXPORT_BUFFERS_RUN_ROOT of one run of tests/export_buffers.rs.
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


matrix = load(HERE.parent / "owned_array/matrix.py")
matrix.HERE = HERE
matrix.runner = load(HERE / "runtime.py").runner
matrix.document_groups = lambda _generated: {}

if __name__ == "__main__":
    sys.exit(matrix.main())
