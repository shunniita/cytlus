#!/usr/bin/env python3
"""Run enum-constructor fixtures with the owned-array executor and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_array_runtime", HERE.parent / "owned_array/runtime.py")
array = importlib.util.module_from_spec(spec)
spec.loader.exec_module(array)
array.SUITES = HERE
runner = array.runner
runner.FIXTURES = HERE / "explicit"
runner.SUITE_PINS = {
    "explicit": "984b625d7db4556c1168e8b87bf8444973b0c38a8fd390e1f47d4a6f0f25ecfa",
    "omitted": "9f32c096021db15eaf935a449ae82d6b02f64f0c6a9c46ee59888412e765f9b2",
}

if __name__ == "__main__":
    sys.exit(runner.main())
