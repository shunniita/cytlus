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
    "declared": "450b9ce8fd8583b86ef2864a45e627ab755dc41f2a3c5764dd64c3d963cb57b5",
    "listed": "32e04236ae9abd4023531114a983685821074850e9ba4f2c33e65ec661151030",
    "temporary": "cfbb52c9fc50d9b53f7df01c1cde7456848d7ef310a1a3fbc855281561204a19",
    "zero": "919c8e3a2aa4eefd60651a7f4bb8f166aa6b8a431ef2c071f63095bc4b3d9311",
}

if __name__ == "__main__":
    sys.exit(runner.main())
