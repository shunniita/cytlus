#!/usr/bin/env python3
"""Run owned-array fixtures with the owned-string executor and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_string_runtime", HERE.parent / "owned_string/runtime.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
runner.FIXTURES = HERE / "runtime"
runner.SUITE_PINS = {
    "runtime": "acc537ee2f5aa2a7250c4ec8d9abfa1d823d0d7324ee755bac24d8d68a218ff4",
}

if __name__ == "__main__":
    sys.exit(runner.main())
