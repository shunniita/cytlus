"""Compare guard-free programs against the last compiler without match guards."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "8de05047bf356c8db637646ec1d856abb51d86a5"
BASELINE = ROOT / "target/test-logs/match-guards/baseline-8de0504"
PROFILES = ("hosted", "freestanding")

sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import digest, load_result, result_hashes, run_compiler, save_result


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def start_file(path):
    return git("show", f"{START}:{path}")


def inputs():
    yield "matrix", "matrix.cyt", {
        name: start_file(f"tests/match_patterns/{name}")
        for name in ("matrix.cyt", "support.cyt")
    }
    examples = json.loads(start_file("tests/tagged_unions/examples.json"))
    document = start_file(examples["document"]).decode("utf-8")
    blocks = dict(re.findall(r"<!-- tu-example: (\w+) -->\s*```cytlus\n(.*?)```", document, re.S))
    for example in examples["examples"]:
        if example["id"] == "pattern_guard":
            continue
        yield f"doc-{example['id']}", "main.cyt", {
            name: blocks[block].encode("utf-8") for name, block in example["files"].items()
        }
    contracts = start_file("tests/match_patterns_contract.rs").decode("utf-8")
    for name in (
        "alternatives_take_the_leftmost_matching_binding",
        "observed_binding_keeps_its_value_after_the_place_is_replaced",
        "subject_runs_once_before_the_first_matching_arm_and_defer_runs_on_scope_exit",
        "generic_match_runs_for_distinct_payload_types",
    ):
        body = contracts.split(f"fn {name}()", 1)[1].split("#[test]", 1)[0]
        source, = re.findall(r'r#"(.*?)"#', body, re.S)
        yield f"contract-{name}", "main.cyt", {"main.cyt": source.encode("utf-8")}


def compare(label, expected, actual):
    if expected != actual:
        raise ValueError(f"unexpected change in {label}")


def capture_allowed():
    status = git("status", "--porcelain", "--", "src", "Cargo.toml", "Cargo.lock", "build.rs", ".cargo")
    if git("rev-parse", "HEAD").decode().strip() != START or status.strip():
        raise ValueError("capture requires the unmodified start compiler source")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=lambda path: Path(path).resolve(strict=True))
    parser.add_argument("--capture", action="store_true")
    args = parser.parse_args()
    manifest_path = BASELINE / "guard-free-manifest.json"
    if args.capture:
        capture_allowed()
        if manifest_path.exists():
            raise ValueError(f"baseline already exists: {manifest_path}")
    else:
        manifest = json.loads(manifest_path.read_bytes())
        compare("start revision", START, manifest["start"])

    receipts = {}
    control = None
    for label, entry, files in inputs():
        directory = BASELINE / "guard-free-inputs" / label
        directory.mkdir(parents=True, exist_ok=True)
        for filename, content in files.items():
            target = directory / filename
            if args.capture:
                target.write_bytes(content)
            else:
                compare(f"frozen input {label}/{filename}", content, target.read_bytes())
        for profile in PROFILES:
            result = run_compiler(str(args.compiler), directory, entry, profile)
            identity = f"{label}/{profile}"
            record = BASELINE / "guard-free-observations" / identity
            if args.capture:
                save_result(record, result)
                receipts[identity] = result_hashes(result)
            else:
                expected = load_result(record)
                compare(f"receipt {identity}", manifest["observations"][identity], result_hashes(expected))
                compare(identity, expected, result)
                receipts[identity] = result_hashes(result)
            if control is None and result[0] == 0:
                control = result

    if not args.capture:
        compare("observation labels", manifest["observations"].keys(), receipts.keys())
    if control is None:
        raise ValueError("baseline must contain an accepted input")
    code, stdout, stderr = control
    try:
        compare("negative control", control, (code, stdout + b"\n", stderr))
    except ValueError:
        pass
    else:
        raise ValueError("negative control matched changed generated C")
    if args.capture:
        manifest = {
            "start": START,
            "compiler_sha256": digest(args.compiler.read_bytes()),
            "observations": receipts,
        }
        manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"PASS {len(receipts)} observations; negative control detected changed C; logs={BASELINE}")


if __name__ == "__main__":
    main()
