"""Check the external integer ABI with separately compiled C declarations."""
import argparse
from pathlib import Path
import shutil
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tests" / "result_errdefer"))
from run_integration import digest, run, save


def generate(cli, source, folder, freestanding, label):
    flags = ["--freestanding"] if freestanding else []
    result = run([cli, *flags, source], folder, label)
    if not result.stdout or result.stderr:
        raise ValueError(f"{label}: expected generated C without diagnostics")
    generated = folder / (label + ".c")
    generated.write_bytes(result.stdout)
    return generated


def check_prototypes(cc, flags, generated, folder):
    library = folder / "vendor.o"
    program = folder / "program.o"
    run([*cc, "-c", HERE / "vendor.c", "-o", library], folder, "library")
    run([*cc, *flags, "-include", HERE / "vendor.h", "-c", generated, "-o", program],
        folder, "widths")
    exe = folder / ("widths.exe" if sys.platform == "win32" else "widths")
    run([*cc, program, library, "-o", exe], folder, "link")
    observed = run([exe], folder, "execute")
    if observed.stdout or observed.stderr:
        raise ValueError("unexpected output from the integer-width example")

    header = (HERE / "vendor.h").read_text(encoding="utf-8")
    for name, replacement in [("signedness", "const uint8_t"), ("const", "int8_t")]:
        changed = header.replace("const int8_t *read_i8", replacement + " *read_i8")
        if changed == header:
            raise ValueError("negative control did not change the C declaration")
        wrong = folder / (name + ".h")
        wrong.write_text(changed, encoding="utf-8")
        result = run([*cc, *flags, "-include", wrong, "-fsyntax-only", generated],
                     folder, name, expected_exit=1)
        if b"transfer" not in result.stderr:
            raise ValueError(f"{name}: expected a diagnostic for transfer")


def check_dependencies(cc, flags, nm, sources, folder):
    dependencies = {}
    for name, source in sources.items():
        obj = folder / (name + ".o")
        # Taking a local's address can add a stack guard even when Cytlus emits no helper.
        run([*cc, *flags, "-fno-stack-protector", "-c", source, "-o", obj], folder, name + "-object")
        result = run([nm, "-u", obj], folder, name + "-symbols")
        dependencies[name] = {line.split()[-1] for line in result.stdout.splitlines() if line.strip()}
    if dependencies["reference"] != dependencies["value"]:
        raise ValueError(f"reference passing changed undefined symbols: {dependencies}")
    observed = {symbol.lstrip(b"_") for symbol in dependencies["value"]}
    if not {b"store_value", b"load_value"} <= observed:
        raise ValueError(f"missing foreign functions: {observed}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    cli = parser.parse_args().compiler.resolve(strict=True)
    logs = ROOT / "target/test-logs/extern-scalar-references"
    logs.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="abi-", dir=logs))
    print(root, flush=True)
    inputs = [cli, Path(__file__), HERE / "widths.cyt", HERE / "vendor.c", HERE / "vendor.h",
              ROOT / "tests/result_errdefer/run_integration.py"]
    save(root / "inputs.json", {str(path): digest(path) for path in inputs})

    for profile in ("hosted", "freestanding"):
        dest = root / profile
        dest.mkdir()
        free = profile == "freestanding"
        flags = ["-ffreestanding", "-fno-builtin"] if free else []
        generated = generate(cli, HERE / "widths.cyt", dest, free, "widths")
        pairs = {}
        for name, mut_type, read_type, write_arg, read_arg in [
            ("reference", "&mut i32", "&i32", "&mut n", "&n"),
            ("value", "i32", "i32", "n", "n"),
        ]:
            source = dest / (name + ".cyt")
            source.write_text(f'extern "C" fn store_value(x: {mut_type});\n'
                              f'extern "C" fn load_value(x: {read_type}) -> i32;\n'
                              f'fn main() -> i32 {{let mut n=7; store_value({write_arg}); '
                              f'return load_value({read_arg});}}\n', encoding="utf-8")
            pairs[name] = generate(cli, source, dest, free, name)
        c = pairs["reference"].read_text(encoding="utf-8")
        if "store_value(&n);" not in c or "load_value(&n)" not in c:
            raise ValueError("reference calls must pass the address of n")

        for compiler, symbol_tool in [("gcc", "nm"), ("clang", "llvm-nm")]:
            executable, nm = shutil.which(compiler), shutil.which(symbol_tool)
            if not executable or not nm:
                raise RuntimeError(f"missing {compiler} or {symbol_tool}")
            cc = [executable, "-std=c99", "-pedantic-errors", "-Wall", "-Wextra", "-Werror", "-O2"]
            lane = dest / compiler
            lane.mkdir()
            check_prototypes(cc, flags, generated, lane)
            check_dependencies(cc, flags, nm, pairs, lane)
    print("ABI: 4 executions, 8 rejected declarations, 4 symbol comparisons passed")


if __name__ == "__main__":
    main()
