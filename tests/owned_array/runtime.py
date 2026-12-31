#!/usr/bin/env python3
"""Run owned-array fixtures with the owned-string executor and their own fixed oracles."""
import importlib.util
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_string_runtime", HERE.parent / "owned_string/runtime.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
runner.FIXTURES = HERE / "runtime"
# Another feature can keep its own suites and still use this executor and the C in common/.
SUITES = HERE
runner.SUITE_PINS = {
    "coexist": "6afde0dd6b9615063cac859c0bbdd0b9d423c4352b8ca4eb82d872b5a22db20c",
    "foreach": "dad520734e53dad8c2d48458ca9be0392fcb81ef016441cbfdfdecb930c2f223",
    "generic": "cc68ee0a0850036bf03e3139f9f48bac232278f64411753bf17216ce80c00b17",
    "growth": "c34a774c3e62aa09e43282bb4f100ddf7c8e93032ea2a4421549f851bb202c5c",
    "index": "89cfad0d5d0a2c6e4760506a7cdeccd6949bed70a69f7b42f4f37c9dc3add143",
    "lifecycle": "14110cf6235e25694b68b736dca6556f00064ec9c11d5d8dfc1a7ee013edcfd2",
    "order": "dc9c2a16c1c5c2c2790e242127b5e4595b115eb59ec871d3954ab20def0219d8",
    "regions": "137c4ae46e3957fb2a2a5f23d5084a209b405f1cce440f107a019a420bad9a80",
    "slices": "d13e2fb8535e34058002945dced763465e7767f8583c3c60d976f8785f247bc0",
    "runtime": "acc537ee2f5aa2a7250c4ec8d9abfa1d823d0d7324ee755bac24d8d68a218ff4",
}

def compile_with_cli(compiler, generated, output):
    """Compile the entry of each profile; a suite's declarations.cyt stands in for the array module."""
    for profile in runner.PROFILES:
        directory = generated / profile
        directory.mkdir()
        entry = (generated / "entry.cyt").read_bytes()
        hosted = generated / "hosted.cyt"
        if profile == "hosted" and hosted.exists():
            entry += hosted.read_bytes()
        (directory / "main.cyt").write_bytes(entry)
        for source, module in (("declarations.cyt", "array.cyt"), ("lib.cyt", "lib.cyt")):
            if (generated / source).exists():
                shutil.copyfile(generated / source, directory / module)
        flags = ["--freestanding"] if profile == "freestanding" else []
        result = runner.execute([compiler.resolve(), *flags, directory / "main.cyt"], output / f"cli-{profile}", 120)
        if result["exit"] != 0 or result["error"] or result["timed_out"]:
            raise ValueError(f"CLI compilation failed: {profile}")
        (generated / f"{profile}.c").write_bytes(bytes.fromhex(result["stdout"]))


def input_directory(args, output, _expected):
    """Both entry points take the shared and suite files from here, so they cannot drift apart."""
    if args.compiler:
        generated = output / "cli-input"
        generated.mkdir()
    elif args.generated:
        generated = args.generated.resolve()
    else:
        raise ValueError("--generated or --compiler is required")
    for source in (HERE / "common", SUITES / args.suite):
        for path in source.iterdir():
            shutil.copyfile(path, generated / path.name)
    if args.compiler:
        compile_with_cli(args.compiler, generated, output)
    return generated


runner.input_directory = input_directory

if __name__ == "__main__":
    sys.exit(runner.main())
