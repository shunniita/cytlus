"""Compile public CLI output and check the shared source-derived runtime oracles."""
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "target/nc11-runtime")
    args = parser.parse_args()
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    records = []
    failures = []

    def run(argv, label):
        result = subprocess.run([str(item) for item in argv], cwd=ROOT, capture_output=True)
        (args.output / (label + ".stdout")).write_bytes(result.stdout)
        (args.output / (label + ".stderr")).write_bytes(result.stderr)
        executable = Path(shutil.which(str(argv[0])) or argv[0]).resolve()
        records.append(dict(argv=[str(item) for item in argv], cwd=str(ROOT), exit=result.returncode,
                            executable=str(executable), executable_sha256=hashlib.sha256(executable.read_bytes()).hexdigest(),
                            stdout=result.stdout.decode(errors="replace"), stderr=result.stderr.decode(errors="replace")))
        return result

    generated_dir = args.output / "generated"
    generated_dir.mkdir(exist_ok=True)
    built = run(["cargo", "build", "--locked", "--offline", "--message-format=json"], "build")
    if built.returncode:
        failures.append("compiler build")
    else:
        expected = json.loads((FIXTURES / "expected.json").read_text())
        artifacts = [item for item in map(json.loads, built.stdout.splitlines())
                     if item.get("reason") == "compiler-artifact"
                     and item["target"]["name"] == "cytlusc" and item.get("executable")]
        if len(artifacts) != 1:
            raise RuntimeError("cargo must report exactly one cytlusc executable")
        cli = Path(artifacts[0]["executable"])
        for case, profile in itertools.product(sorted(expected), ["Hosted", "Freestanding"]):
            argv = [cli]
            if profile == "Freestanding":
                argv.append("--freestanding")
            generated = run([*argv, FIXTURES / case / "root.cyt"], f"{case}-{profile}-generate")
            if generated.returncode or generated.stderr or not generated.stdout:
                failures.append(f"{case}-{profile} generation")
                continue
            (generated_dir / f"{case}-{profile}.c").write_bytes(generated.stdout)
        for case, compiler, standard, optimization, profile in itertools.product(
                sorted(expected), ["gcc", "clang"], ["c99", "c23"], ["O0", "O2"], ["Hosted", "Freestanding"]):
            label = "-".join([case, compiler, standard, optimization, profile])
            cc = shutil.which(compiler)
            if cc is None:
                raise RuntimeError(f"required C compiler missing: {compiler}")
            c = generated_dir / f"{case}-{profile}.c"
            if not c.is_file():
                continue
            obj = args.output / (label + ".o")
            exe = args.output / (label + (".exe" if os.name == "nt" else ""))
            flags = ["-std=" + standard, "-" + optimization, "-pedantic-errors", "-Werror=incompatible-pointer-types", "-Werror=implicit-function-declaration"]
            if profile == "Freestanding":
                flags += ["-ffreestanding", "-fno-builtin"]
            built = run([cc, *flags, "-c", c, "-o", obj], label + "-compile")
            if built.returncode:
                failures.append(label + " compile")
                continue
            linked = run([cc, obj, FIXTURES / case / "host.c", "-o", exe], label + "-link")
            if linked.returncode:
                failures.append(label + " link")
                continue
            actual = run([exe], label + "-run")
            want = expected[case]
            if actual.returncode != want["exit"] or actual.stdout.decode().replace("\r\n", "\n") != want["stdout"] or actual.stderr:
                failures.append(label + " oracle")
    hashes = {"runtime/" + path.relative_to(FIXTURES).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
              for path in FIXTURES.rglob("*") if path.is_file()}
    hashes.update({"generated/" + path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                   for path in generated_dir.glob("*.c")})
    (args.output / "results.json").write_text(json.dumps(dict(records=records, failures=failures, hashes=hashes), indent=2))
    print(f"{len(records)} commands; {len(failures)} failures")
    for failure in failures:
        print(failure)
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
