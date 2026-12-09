import hashlib
import sys
from pathlib import Path

SUPPORT = Path(__file__).resolve().parents[1] / "test_support"
sys.path.insert(0, str(SUPPORT))
from cargo_artifact import cytlusc_executable


def record_compiler(build, checks, input_hashes):
    try:
        if build["exit_code"] != 0:
            raise ValueError("Cargo build did not succeed")
        path = cytlusc_executable(build["stdout"])
        input_hashes[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest()
    except (KeyError, OSError, TypeError, ValueError) as error:
        checks.append({"check": "cytlusc-exists", "passed": False, "error": str(error)})
        return None
    checks.append({"check": "cytlusc-exists", "passed": True, "path": str(path)})
    return path
