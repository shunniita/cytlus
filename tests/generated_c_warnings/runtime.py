#!/usr/bin/env python3
"""Run conversions and array literals with the executor for exported functions and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("export_buffers_runtime", HERE.parent / "export_buffers/runtime.py")
exports = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exports)
exports.array.SUITES = HERE
runner = exports.runner
runner.FIXTURES = HERE / "stops"
runner.SUITE_PINS = {
    "order": "88972b833697e92cc17ff01e0e8c9d77274c1104739db12a14e4e2c26d3a345b",
    "stops": "b16dd14377de6927aae053eed903f5901d9e505b445467edd53ea76bf8f4b64d",
}

if __name__ == "__main__":
    sys.exit(runner.main())
