#!/usr/bin/env python3
"""Run slices of `#[repr(C)]` structs with the executor for exported functions and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("export_buffers_runtime", HERE.parent / "export_buffers/runtime.py")
exports = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exports)
exports.array.SUITES = HERE
runner = exports.runner
runner.FIXTURES = HERE / "state"
runner.SUITE_PINS = {
    "state": "3ab57dceab65453510c3f4fbfff25347dab106f099252827c81c96245973fdf9",
}

if __name__ == "__main__":
    sys.exit(runner.main())
