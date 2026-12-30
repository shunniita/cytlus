#!/usr/bin/env python3
"""Run repeat-literal fixtures with the owned-array executor and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_array_runtime", HERE.parent / "owned_array/runtime.py")
array = importlib.util.module_from_spec(spec)
spec.loader.exec_module(array)
array.SUITES = HERE
runner = array.runner
runner.FIXTURES = HERE / "listed"
runner.SUITE_PINS = {
    "listed": "32e04236ae9abd4023531114a983685821074850e9ba4f2c33e65ec661151030",
}

if __name__ == "__main__":
    sys.exit(runner.main())
