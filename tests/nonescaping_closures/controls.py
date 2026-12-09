"""Check recursive environment discrimination and generated object dependencies."""
import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = Path(__file__).with_name("runtime")
LANES = list(itertools.product(["gcc", "clang"], ["c99", "c23"], ["O0", "O2"],
                               ["Hosted", "Freestanding"]))


def require(condition, evidence):
    if not condition:
        raise RuntimeError(str(evidence))


def flags(standard, optimization, profile):
    result = ["-std=" + standard, "-" + optimization, "-pedantic-errors",
              "-Werror=incompatible-pointer-types", "-Werror=implicit-function-declaration"]
    if profile == "Freestanding":
        result += ["-ffreestanding", "-fno-builtin"]
    return result


def generate(cli, source, profile, output, label, run):
    args = [cli, *(["--freestanding"] if profile == "Freestanding" else []), source]
    result = run(args, label + "-generate")
    require(result.returncode == 0 and not result.stderr and result.stdout, label)
    c = output / (label + ".c")
    c.write_bytes(result.stdout)
    return c


def environment_control(cli, output, run):
    source = (FIXTURES / "recursive_frames/root.cyt").read_text()
    require(source.count("pair(previous,own)") == 1, "recursive frame control source changed")
    swapped = output / "swapped.cyt"
    swapped.write_text(source.replace("pair(previous,own)", "pair(own,previous)"))
    expected = json.loads((FIXTURES / "expected.json").read_text())["recursive_frames"]
    generated = {profile: generate(cli, swapped, profile, output, "swapped-" + profile, run)
                 for profile in ["Hosted", "Freestanding"]}
    detected = []
    for compiler, standard, optimization, profile in LANES:
        label = "-".join(["swapped", compiler, standard, optimization, profile])
        obj = output / (label + ".o")
        exe = output / (label + (".exe" if os.name == "nt" else ""))
        compiled = run([compiler, *flags(standard, optimization, profile), "-c", generated[profile],
                        "-o", obj], label + "-compile")
        require(compiled.returncode == 0, label)
        linked = run([compiler, obj, FIXTURES / "recursive_frames/host.c", "-o", exe], label + "-link")
        require(linked.returncode == 0, label)
        actual = run([exe], label + "-run")
        observed = dict(exit=actual.returncode, stdout=actual.stdout.decode().replace("\r\n", "\n"))
        require(not actual.stderr and observed == dict(exit=12, stdout=""), (label, observed))
        require(observed != expected, (label, "canonical oracle failed to detect swapped environments"))
        detected.append(dict(lane=label, expected=expected, observed=observed))
    return detected


def object_dependencies(cli, output, run):
    sources = {
        "plain": 'fn test(saved:bool,x:bool)->bool{if x{return saved;}return false;} '
                 '#[export] fn observe(seed:bool,bit:bool)->bool{return test(seed,bit);}',
        "callback": 'fn test(cb:fn(bool)->bool,x:bool)->bool{return cb(x);} '
                    '#[export] fn observe(seed:bool,bit:bool)->bool{'
                    'let f=fn(arg:bool)->bool{if arg{return seed;}return false;};return test(f,bit);}',
        "external": 'extern "C" fn listener(x:bool)->bool; '
                    'fn test(cb:fn(bool)->bool,x:bool)->bool{return cb(x);} '
                    '#[export] fn observe(seed:bool,bit:bool)->bool{'
                    'let f=fn(arg:bool)->bool{if arg{return listener(seed);}return false;};return test(f,bit);}',
    }
    rows = {}
    for case, source in sources.items():
        path = output / (case + ".cyt")
        path.write_text(source)
        generated = {profile: generate(cli, path, profile, output, case + "-" + profile, run)
                     for profile in ["Hosted", "Freestanding"]}
        for compiler, standard, optimization, profile in LANES:
            key = "-".join([compiler, standard, optimization, profile])
            label = case + "-" + key
            obj = output / (label + ".o")
            result = run([compiler, *flags(standard, optimization, profile), "-c", generated[profile],
                          "-o", obj], label + "-compile")
            require(result.returncode == 0, label)
            cc = Path(shutil.which(compiler)).resolve()
            name = "llvm-nm" if compiler == "clang" else "nm"
            inspector = cc.with_name(name + (".exe" if os.name == "nt" else ""))
            if not inspector.is_file():
                inspector = shutil.which(name) or shutil.which("nm")
            if inspector is None:
                raise RuntimeError(f"required object inspector missing for {compiler}")
            result = run([inspector, "-u", obj], label + "-inspect")
            require(result.returncode == 0 and not result.stderr, label)
            rows[label] = sorted(line.split()[-1] for line in result.stdout.decode().splitlines() if line.strip())
            expected = rows["plain-" + key] + (["listener"] if case == "external" else [])
            require(rows[label] == sorted(expected), (label, rows[label], expected))
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=ROOT / "target/nc12-controls")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    records = []
    results = dict(records=records, passed=False)

    def run(argv, label):
        result = subprocess.run([str(item) for item in argv], cwd=ROOT, capture_output=True, timeout=30)
        (output / (label + ".stdout")).write_bytes(result.stdout)
        (output / (label + ".stderr")).write_bytes(result.stderr)
        executable = Path(shutil.which(str(argv[0])) or argv[0]).resolve()
        records.append(dict(argv=[str(item) for item in argv], cwd=str(ROOT), exit=result.returncode,
                            executable=str(executable), executable_sha256=hashlib.sha256(executable.read_bytes()).hexdigest(),
                            stdout=result.stdout.decode(errors="replace"), stderr=result.stderr.decode(errors="replace")))
        return result

    try:
        results["environment_controls"] = environment_control(args.compiler.resolve(), output, run)
        results["dependencies"] = object_dependencies(args.compiler.resolve(), output, run)
        results["passed"] = True
    finally:
        results["hashes"] = {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                             for path in output.iterdir() if path.suffix in [".cyt", ".c", ".o"]}
        (output / "results.json").write_text(json.dumps(results, indent=2))
    print(f"{len(results['environment_controls'])} environment controls; "
          f"{len(results['dependencies'])} object inspections; {len(records)} commands")


if __name__ == "__main__":
    main()
