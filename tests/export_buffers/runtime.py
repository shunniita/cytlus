#!/usr/bin/env python3
"""Run exported functions from separately compiled C callers, with the owned-array executor and their own fixed oracles."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("owned_array_runtime", HERE.parent / "owned_array/runtime.py")
array = importlib.util.module_from_spec(spec)
spec.loader.exec_module(array)
array.SUITES = HERE
runner = array.runner
runner.FIXTURES = HERE / "values"
runner.SUITE_PINS = {
    "minimal": "72bfa662fd3bac4701716f8b1b0d62efcd0c1ba95b3b94aaef0824801cd4eee8",
    "slices": "8a28960e96099160f203e02b3ff71d8c200ff87141e8fe967a662a522c067c17",
    "types": "8dfb433a17b0c6e875d262797f1f8a6c2184137f83bb5dcb29a173b29b356250",
    "values": "6c6588a1364c83f25121ee102890bf99c4158f0af95808f16eded24e2b19462c",
}
shared_input, shared_command = runner.input_directory, runner.compiler_command


def input_directory(args, output, expected):
    """The executor links driver.c with the generated C; here it is the caller, which sees only the generated header."""
    if args.compiler:
        raise ValueError("the callers need the generated headers; use --generated")
    generated = shared_input(args, output, expected)
    include = {profile: f'#include "{(generated / f"{profile}.h").as_posix()}"' for profile in runner.PROFILES}
    # The header comes first, so it cannot depend on anything that the caller includes.
    header = f"#if CYTLUS_TEST_HOSTED\n{include['hosted']}\n#else\n{include['freestanding']}\n#endif\n"
    # The caller defines what instrumentation.c and preamble.c would add to the generated C.
    (generated / "preamble.c").unlink()
    text = header + (generated / "caller.c").read_text("utf-8") + (generated / "driver.c").read_text("utf-8")
    (generated / "driver.c").write_text(text, "utf-8", newline="\n")
    return generated


def compiler_command(configuration, *paths):
    command = shared_command(configuration, *paths)
    # The conversions of C integers compare against limits that some of the types can never exceed; only GCC warns about it.
    return [*command, "-Wno-type-limits"] if "gcc" in Path(configuration.split()[0]).name else command


runner.input_directory, runner.compiler_command = input_directory, compiler_command

if __name__ == "__main__":
    sys.exit(runner.main())
