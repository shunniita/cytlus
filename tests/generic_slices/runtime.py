#!/usr/bin/env python3
"""Run generic-slice fixtures with the owned-array executor and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_array_runtime", HERE.parent / "owned_array/runtime.py")
array = importlib.util.module_from_spec(spec)
spec.loader.exec_module(array)
array.SUITES = HERE
runner = array.runner
runner.FIXTURES = HERE / "concrete"
runner.SUITE_PINS = {
    "concrete": "d72e37861d97754d339df2ed40e46d71f1e4feed185983bccd423fcc5e5d92aa",
    "foreach": "c55ab43b7f011043dd517cc4994bac3e05fa3829f196ddab5a24a0307512894e",
    "generic": "74cd01adb6fb871263cbfcd15c9863605afe41e3aa45b3edfb996568e77fe1dd",
}

if __name__ == "__main__":
    sys.exit(runner.main())
