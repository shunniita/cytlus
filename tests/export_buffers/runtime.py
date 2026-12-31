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
    "handles": "e69427eb43300afa424f2f65dd001e0a80e15e8103e4933aad8a779b83d70fe2",
    "references": "249ed1aa1eecb0f23e07380fd650fbc33d20549bc278eebe8a8db6f9e3501681",
    "minimal": "43436931ec5a28ab8a06c2a2924c9268aa35bffeebebd8bffd15c5f66c5eed30",
    "slices": "8a28960e96099160f203e02b3ff71d8c200ff87141e8fe967a662a522c067c17",
    "types": "70c8d35767ed393ac5e3b9b79a5607c7170b2a46628d9d3589bab3a670391465",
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
    preamble = generated / "preamble.c"
    if "typedef struct" in (generated / "hosted.h").read_text("utf-8"):
        # Both files define the structs, so they cannot be compiled together.
        preamble.unlink()
    else:
        # Compiling the declarations with the definitions finds the differences that linking does not.
        before = generated / "before_header.c"
        preamble.write_text((before.read_text("utf-8") if before.exists() else "") + header, "utf-8", newline="\n")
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
