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
    "declared": "9efa501dfa5faefd9ec5ec7b78cd238af88e14140708546e9834fd8fc113cde5",
    "listed": "32e04236ae9abd4023531114a983685821074850e9ba4f2c33e65ec661151030",
    "temporary": "791c5507defedfa976f5c3810c1ee96d0a65ffed5382f7a2e68465510327bb76",
    "zero": "919c8e3a2aa4eefd60651a7f4bb8f166aa6b8a431ef2c071f63095bc4b3d9311",
}

if __name__ == "__main__":
    sys.exit(runner.main())
