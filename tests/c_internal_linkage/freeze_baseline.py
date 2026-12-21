"""Freeze the 9808ecd observations that the c-internal-linkage compatibility checks compare against.

Run once with the patched baseline compiler (tests/c_internal_linkage/baseline.patch applied to a
9808ecd worktree); the stored result is never regenerated from an implementation build:

    python3 tests/c_internal_linkage/freeze_baseline.py <patched-compiler> [--baseline-root DIR]
    python3 tests/c_internal_linkage/freeze_baseline.py <patched-compiler> --check-oracle

Per input and profile it records the baseline run, the facts run, the expected keep set computed
here, and the reference run that the patched compiler produces for that keep set.
"""

import argparse
import gzip
import hashlib
import importlib.util
import itertools
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple, Optional

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
COMPAT = HERE / "compat"
NEW_INPUTS = "tests/c_internal_linkage/compat/inputs"
ORACLE = "tests/c_internal_linkage/compat/oracle"
SOURCE_REVISION = "9808ecd"
PROFILES = ["hosted", "freestanding"]
PROBE_VARIABLES = ("CYTLUS_DUMP_FACTS", "CYTLUS_KEEP_FUNCTIONS", "CYTLUS_DUMP_REFERENCE", "CYTLUS_LIBRARY_ENTRY")
# The old-All condition differs per entry point for these; other inputs join when the library output differs.
LIBRARY_FORCED = {"legacy", "generic", "opaque"}
GCC_DIR = "C:/msys64/ucrt64/bin"
STANDARD_COLLISION = re.compile(r"error: fixed C name `[^`]+` conflicts with a <[^>]+>")

# Human review of every intended change, keyed "<entry>:<input>|<profile>" (see intended_changes()).
REVIEWS = {
    "cli:tests/c_internal_linkage/compat/inputs/collision_all.cyt|freestanding":
        "Freestanding checks limits.h names only when c_int is used; dead was the only use, so the sole CHAR_BIT diagnostic goes (3.1, 3.2).",
    "cli:tests/c_internal_linkage/compat/inputs/collision_partial.cyt|hosted":
        "The stddef.h offsetof diagnostic depends on c_int use and goes with dead; CHAR_BIT stays (hosted always checks) so it is still rejected (3.1, 3.2).",
    "cli:tests/c_internal_linkage/compat/inputs/collision_partial.cyt|freestanding":
        "Both diagnostics depended on dead's c_int use in freestanding; both are conditional header collisions (3.1, 3.2).",
}


class Run(NamedTuple):
    exit: int
    stdout: str
    stderr: str
    header: Optional[str]
    facts: Optional[dict]
    reference: Optional[dict]

    def record(self):
        return {"exit": self.exit, "stdout": self.stdout, "stderr": self.stderr, "header": self.header}


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha256_file(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def is_public_main(function):
    return (function["module"] == 0 and function["owner"] == "top_level"
            and function["name"] == "main" and not function["is_instance"])


def expected_keep(facts):
    """Function ids reachable from #[export] functions and the public main, independent of the compiler's keep set."""
    adjacent = defaultdict(list)
    for caller, callee in facts["edges"]:
        adjacent[caller].append(callee)
    seen = {f["id"] for f in facts["functions"] if f["export"] or is_public_main(f)}
    stack = list(seen)
    while stack:
        for callee in adjacent[stack.pop()]:
            if callee not in seen:
                seen.add(callee)
                stack.append(callee)
    return sorted(seen)


def diagnostic_blocks(stderr):
    return [block for block in re.split(r"(?m)^(?=(?:error|warning): )", stderr) if block]


def read_json(path):
    return json.loads(path.read_text("utf-8")) if path.exists() else None


class Freezer:
    def __init__(self, compiler, root, scratch):
        self.compiler, self.root, self.scratch = compiler, root, scratch
        self.stage = scratch / "stage"
        self.counter = itertools.count()
        self.problems = []
        self.sources = {}

    def run(self, path, profile, *, header=False, library=False, facts=False, keep=None, reference=False):
        work = self.scratch / "run" / str(next(self.counter))
        work.mkdir(parents=True)
        env = {k: v for k, v in os.environ.items() if k not in PROBE_VARIABLES}
        if library:
            env["CYTLUS_LIBRARY_ENTRY"] = "1"
        if facts:
            env["CYTLUS_DUMP_FACTS"] = str(work / "facts.json")
        if keep is not None:
            (work / "keep.txt").write_bytes("".join(f"{i}\n" for i in keep).encode())
            env["CYTLUS_KEEP_FUNCTIONS"] = str(work / "keep.txt")
        if reference:
            env["CYTLUS_DUMP_REFERENCE"] = str(work / "reference.json")
        arguments = [str(self.compiler), *(["--freestanding"] if profile == "freestanding" else []), path]
        if header:
            arguments += ["--emit-header", str(work / "out.h")]
        child = subprocess.run(arguments, cwd=self.stage, env=env, capture_output=True, timeout=120)
        if child.returncode not in (0, 1):
            raise RuntimeError(f"{path} [{profile}] exit {child.returncode}: {child.stderr[-400:]!r}")
        header_file = work / "out.h"
        result = Run(child.returncode, child.stdout.decode("utf-8"), child.stderr.decode("utf-8"),
                     header_file.read_text("utf-8") if header_file.exists() else None,
                     read_json(work / "facts.json"), read_json(work / "reference.json"))
        shutil.rmtree(work)
        return result

    def problem(self, label, text):
        self.problems.append(f"{label}: {text}")

    def observe(self, path, profile, library=False):
        label = f"{'library ' if library else ''}{path} [{profile}]"
        flags = {"header": not library and "#[export]" in self.sources[path], "library": library}
        baseline = self.run(path, profile, **flags)
        probe = self.run(path, profile, facts=True, **flags)
        if probe[:4] != baseline[:4]:
            self.problem(label, "the facts run changed the observable output")
        if probe.facts is None:
            return {"baseline": baseline.record()}
        if not library and not flags["header"] and any(f["export"] for f in probe.facts["functions"]):
            # Imports can export functions even when the root has no attributes.
            flags["header"] = True
            with_header = self.run(path, profile, **flags)
            if with_header[:3] != baseline[:3]:
                self.problem(label, "requesting a header changed the compilation")
            baseline = with_header
        expected = expected_keep(probe.facts)
        old_kept = sorted(f["id"] for f in probe.facts["functions"] if f["kept_in_baseline"])
        ref = self.run(path, profile, keep=expected, reference=True, **flags)
        if ref.reference["kept"] != expected:
            self.problem(label, f"reference kept {ref.reference['kept']} but expected {expected}")
        changed = expected != old_kept
        if not changed and ref[:4] != baseline[:4]:
            self.problem(label, "keep set unchanged but the reference output differs from the baseline")
        if ref.exit == 0 and "functions" not in ref.reference:
            self.problem(label, "accepted reference run wrote no function info")
        # "functions" is stale-or-absent unless the run was accepted, so consumers must gate on the exit code.
        reference = {**ref.record(), "kept": ref.reference["kept"],
                     "functions": ref.reference.get("functions") if ref.exit == 0 else None}
        return {"baseline": baseline.record(), "facts": probe.facts, "expected_keep": expected,
                "keep_changed": changed, "reference": reference}

    def intended_changes(self, observations, entry):
        changes, used = [], set()
        for key, observation in observations.items():
            reference = observation.get("reference")
            if reference is None:
                continue
            base = observation["baseline"]
            if (base["exit"] == 0) == (reference["exit"] == 0) and base["stderr"] == reference["stderr"]:
                continue
            before = Counter(diagnostic_blocks(base["stderr"]))
            after = Counter(diagnostic_blocks(reference["stderr"]))
            removed, added = sorted((before - after).elements()), sorted((after - before).elements())
            review_key = f"{entry}:{key}"
            sound = not added and bool(removed) and all(STANDARD_COLLISION.match(b) for b in removed)
            if not sound:
                self.problem(review_key, "change is not only removed standard-header collision diagnostics")
            used.add(review_key)
            path, profile = key.split("|")
            changes.append({"input": path, "profile": profile, "entry": entry, "removed": removed, "added": added,
                            "baseline_exit": base["exit"], "reference_exit": reference["exit"],
                            "accepted_now": base["exit"] != 0 and reference["exit"] == 0,
                            "reviewed": sound and review_key in REVIEWS, "note": REVIEWS.get(review_key, "")})
        return changes, used

    def stage_inputs(self):
        char = load_module("char_type_compat", self.root / "tests/char_type/compat.py")
        helpers = load_module("match_patterns_compat", self.root / "tests/match_patterns/compat.py")
        inventory = json.loads(gzip.decompress((self.root / "tests/char_type/compat/inventory.json.gz").read_bytes()))
        files = {p: h for p, h in inventory["files"].items() if p.endswith(".cyt")}
        helpers.stage_inputs(self.root, files, self.stage)
        for path in files:
            self.sources[path] = (self.stage / path).read_text("utf-8")
        added = sorted(p.relative_to(REPO).as_posix() for p in (REPO / NEW_INPUTS).glob("*.cyt"))
        for path in added + sorted(p.relative_to(REPO).as_posix() for p in (REPO / NEW_INPUTS).glob("*.c")):
            (self.stage / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(REPO / path, self.stage / path)
            self.sources[path] = (REPO / path).read_text("utf-8")
        return char, helpers, inventory, [*inventory["entries"], *added]

    def verify_char_type(self, char, helpers, inventory, observations):
        known = char.load_baseline(helpers, inventory)
        observed = {}
        for key, observation in observations.items():
            path, profile = key.split("|")
            if (path, profile) in known:
                b = observation["baseline"]
                observed[(path, profile)] = (b["exit"], helpers.digest(b["stdout"].encode()), b["stderr"].encode())
        return len(observed), char.differences(helpers, inventory, known, observed)

    def library_set(self, observations):
        results = {}
        for path in sorted(p for p in self.sources if p.startswith(NEW_INPUTS) and p.endswith(".cyt")):
            for profile in PROFILES:
                observation = self.observe(path, profile, library=True)
                cli = observations[f"{path}|{profile}"]["baseline"]
                same = all(observation["baseline"][k] == cli[k] for k in ("exit", "stdout", "stderr"))
                if not same or Path(path).stem in LIBRARY_FORCED:
                    results[f"{path}|{profile}"] = observation
        return results

    def write_library_files(self, library, output):
        folder = output / "library_entry"
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir(parents=True)
        for key, observation in library.items():
            path, profile = key.split("|")
            stem = f"{Path(path).stem}.{profile}"
            final = observation.get("reference") or observation["baseline"]
            if final["exit"] == 0:
                # The Rust test compares against the returned String, which has no trailing newline.
                assert final["stdout"].endswith("\n")
                (folder / f"{stem}.c").write_bytes(final["stdout"][:-1].encode())
            else:
                (folder / f"{stem}.err").write_bytes(final["stderr"].encode())
            reference = observation.get("reference")
            body = {"kept": reference["kept"], "functions": reference["functions"]} if reference else {"rejected_before_keep": True}
            (folder / f"{stem}.json").write_bytes((json.dumps(body, sort_keys=True, indent=1) + "\n").encode())

    def runtime_expectations(self, observations, output):
        folder = output / "runtime"
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir(parents=True)
        env = {**os.environ, "PATH": os.pathsep.join([GCC_DIR, os.environ["PATH"]]) if Path(GCC_DIR).is_dir() else os.environ["PATH"]}
        count = 0
        for path in sorted(p for p in self.sources if p.startswith(NEW_INPUTS) and p.endswith(".cyt")):
            if not self.sources[path].startswith("// 6.5"):
                continue
            stem = Path(path).stem
            baseline = observations[f"{path}|hosted"]["baseline"]
            if baseline["exit"] != 0:
                self.problem(path, "6.5 input must be accepted by the baseline in hosted mode")
                continue
            work = self.scratch / "runtime" / stem
            work.mkdir(parents=True)
            (work / "generated.c").write_bytes(baseline["stdout"].encode())
            if baseline["header"] is not None:
                (work / f"{stem}.h").write_bytes(baseline["header"].encode())
            caller = [str(self.stage / NEW_INPUTS / f"{stem}.c")] if f"{NEW_INPUTS}/{stem}.c" in self.sources else []
            flags = ["-std=c11", "-Wall", "-Wextra", "-Werror"]
            command = lambda: ["gcc", *flags, str(work / "generated.c"), *caller, "-I", str(work), "-o", str(work / "program")]
            build = subprocess.run(command(), env=env, capture_output=True)
            if build.returncode != 0 and b"unused-parameter" in build.stderr:
                flags.remove("-Wextra")
                build = subprocess.run(command(), env=env, capture_output=True)
            if build.returncode != 0:
                self.problem(path, f"gcc rejected the baseline C: {build.stderr.decode()[-300:]}")
                continue
            ran = subprocess.run([str(work / "program")], capture_output=True, timeout=30)
            body = {"input": path, "profile": "hosted", "compiler": "gcc", "flags": flags, "exit_code": ran.returncode,
                    "stdout": ran.stdout.decode("latin-1")}
            if "-Wextra" not in flags:
                body["note"] = "-Wextra dropped: the baseline C trips -Wunused-parameter"
            (folder / f"{stem}.json").write_bytes((json.dumps(body, sort_keys=True, indent=1) + "\n").encode())
            count += 1
        return count

    def check_oracle(self):
        self.stage = REPO
        failures = 0
        for path in sorted((REPO / ORACLE).glob("*.cyt")):
            text = path.read_text("utf-8")
            marks = dict(re.findall(r"^// (kept|edges|old):(.*)$", text, re.M))
            if "kept" not in marks:
                continue
            facts = self.run(f"{ORACLE}/{path.name}", "hosted", facts=True).facts
            names = {f["id"]: f["name"] for f in facts["functions"]}
            got = {
                "kept": sorted(names[i] for i in expected_keep(facts)),
                "edges": sorted(f"{names[a]}->{names[b]}" for a, b in facts["edges"]),
                "old": sorted(f["name"] for f in facts["functions"] if f["kept_in_baseline"]),
            }
            for key, value in got.items():
                want = sorted(x.strip() for x in marks.get(key, "").split(",") if x.strip())
                if key in marks and want != value:
                    failures += 1
                    print(f"FAIL {path.name} {key}: expected {want}, got {value}")
            print(f"ok   {path.name}: kept {got['kept']}")
        print("oracle check", "FAILED" if failures else "passed")
        return 1 if failures else 0


def git_revision(root):
    return subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip()


def check_worktree(root):
    status = subprocess.check_output(["git", "-C", str(root), "status", "--short"], text=True).splitlines()
    return [line for line in status if not (line[3:].startswith("src/") or line[3:] == "tests/baseline_library_entry.rs")]


def freeze(compiler, root, output, scratch, jobs):
    started = time.time()
    fz = Freezer(compiler, root, scratch)
    revision = git_revision(root)
    if not revision.startswith(SOURCE_REVISION):
        raise ValueError(f"baseline worktree is at {revision}, not {SOURCE_REVISION}")
    for line in check_worktree(root):
        fz.problem("baseline worktree", f"unexpected change: {line}")
    char, helpers, inventory, entries = fz.stage_inputs()

    cases = [(path, profile) for path in entries for profile in PROFILES]
    with ThreadPoolExecutor(jobs) as pool:
        results = list(pool.map(lambda case: fz.observe(*case), cases))
    observations = {f"{path}|{profile}": result for (path, profile), result in zip(cases, results)}

    compared, differences = fz.verify_char_type(char, helpers, inventory, observations)
    for line in differences:
        fz.problem("char-type hash", line)
    library = fz.library_set(observations)
    changes, used = fz.intended_changes(observations, "cli")
    library_changes, library_used = fz.intended_changes(library, "library")
    changes += library_changes
    for change in changes:
        if not change["reviewed"]:
            fz.problem(f"{change['entry']}:{change['input']}|{change['profile']}", "intended change is not reviewed")
    for stale in sorted(set(REVIEWS) - used - library_used):
        fz.problem(stale, "review recorded for a change that does not exist")
    runtime = fz.runtime_expectations(observations, output)
    fz.write_library_files(library, output)

    rejected = sum("facts" not in o for o in observations.values())
    metadata = {
        "source_revision": SOURCE_REVISION,
        "baseline_patch_sha256": sha256_file(HERE / "baseline.patch"),
        "compiler_sha256": sha256_file(compiler),
        "counts": {
            "inputs": len(entries), "observations": len(observations), "rejected_before_keep": rejected,
            "keep_changed": sum(bool(o.get("keep_changed")) for o in observations.values()),
            "baseline_accepted": sum(o["baseline"]["exit"] == 0 for o in observations.values()),
            "intended_changes": len(changes), "library_entry": len(library), "runtime": runtime,
        },
    }
    frozen = {"metadata": metadata, "profiles": PROFILES, "entries": entries, "files": fz.sources,
              "observations": observations, "library_entry": library, "intended_changes": changes}
    # mtime=0 keeps the gzip bytes reproducible.
    packed = gzip.compress(json.dumps(frozen, sort_keys=True, separators=(",", ":")).encode(), mtime=0)
    (output / "inventory.json.gz").write_bytes(packed)

    print(json.dumps(metadata, indent=1))
    print(f"char-type cross-check: {compared} observations compared, {len(differences)} differences")
    for change in changes:
        print(f"intended change [{change['entry']}] {change['input']} [{change['profile']}]: "
              f"accepted_now={change['accepted_now']} reviewed={change['reviewed']} removed={len(change['removed'])}")
    for problem in fz.problems:
        print(f"PROBLEM {problem}")
    print(f"{'FAIL' if fz.problems else 'PASS'} freeze in {time.time() - started:.0f}s; inventory {len(packed)} bytes")
    return 1 if fz.problems else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--baseline-root", type=Path, default=REPO / "target/wt-cil-baseline")
    parser.add_argument("--output", type=Path, default=COMPAT)
    parser.add_argument("--scratch", type=Path)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--check-oracle", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    scratch = Path(tempfile.mkdtemp(dir=args.scratch))
    try:
        compiler = args.compiler.resolve()
        if args.check_oracle:
            return Freezer(compiler, args.baseline_root.resolve(), scratch).check_oracle()
        return freeze(compiler, args.baseline_root.resolve(), args.output.resolve(), scratch, args.jobs)
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
