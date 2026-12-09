"""Run 32-lane C parity/trap/guide checks and negative controls for const-bitwise-shifts."""

import argparse
from pathlib import Path
import re
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import digest, run, save

PARITY_CTFE_NAMES = (
    "CT_I8_NOT0",
    "CT_I16_NOT0",
    "CT_I32_NOT0",
    "CT_I64_NOT0",
    "CT_U8_NOT0",
    "CT_U16_NOT0",
    "CT_U32_NOT0",
    "CT_U64_NOT0",
)
GUIDE_CTFE_NAMES = (
    "ENABLE_BIT",
    "READY_BIT",
    "CONTROL_MASK",
    "BUFFER_BYTES",
    "ARITH_SIGN",
    "WRAP_SIGN",
    "INIT_FLAGS",
)

PARITY_HARNESS = r"""#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int32_t check_i8(int8_t z, int8_t one, int8_t min_v, int8_t neg5, int8_t sh1, int8_t sh7, int8_t a, int8_t b, int8_t c, int8_t d);
int32_t check_i16(int16_t z, int16_t one, int16_t min_v, int16_t neg5, int16_t sh1, int16_t sh15, int16_t a, int16_t b, int16_t c, int16_t d);
int32_t check_i32(int32_t z, int32_t one, int32_t min_v, int32_t neg5, int32_t sh1, int32_t sh31, int32_t a, int32_t b, int32_t c, int32_t d);
int32_t check_i64(int64_t z, int64_t one, int64_t min_v, int64_t neg5, int64_t sh1, int64_t sh63, int64_t a, int64_t b, int64_t c, int64_t d);
int32_t check_u8(uint8_t z, uint8_t one, uint8_t max_v, uint8_t half, uint8_t sh1, uint8_t sh7, uint8_t a, uint8_t b, uint8_t d);
int32_t check_u16(uint16_t z, uint16_t one, uint16_t max_v, uint16_t half, uint16_t sh1, uint16_t sh15, uint16_t a, uint16_t b, uint16_t d);
int32_t check_u32(uint32_t z, uint32_t one, uint32_t max_v, uint32_t half, uint32_t sh1, uint32_t sh31, uint32_t a, uint32_t b, uint32_t d);
int32_t check_u64(uint64_t z, uint64_t one, uint64_t max_v, uint64_t half, uint64_t sh1, uint64_t sh63, uint64_t a, uint64_t b, uint64_t d);
int32_t check_arrays(int32_t idx);
int8_t trap_i8(int8_t sh);
int64_t trap_i64(int64_t sh);
uint8_t trap_u8(uint8_t sh);
uint64_t trap_u64(uint64_t sh);

static void on_abort(int sig) {
    (void)sig;
    fputs("CYTLUS_ABORT\n", stdout);
    fflush(stdout);
    _Exit(43);
}

void cytlus_trap_handler(void) {
    fputs("CYTLUS_TRAP_HANDLER\n", stdout);
    fflush(stdout);
    _Exit(97);
}

int main(int argc, char **argv) {
    signal(SIGABRT, on_abort);
    if (argc != 2 || strcmp(argv[1], "parity") == 0) {
        if (check_i8(0, 1, INT8_MIN, -5, 1, 7, 85, 15, 64, 51) != 0) return 1;
        if (check_i16(0, 1, INT16_MIN, -5, 1, 15, 21845, 255, 16384, 13107) != 0) return 2;
        if (check_i32(0, 1, INT32_MIN, -5, 1, 31, 1431655765, 65535, 1073741824, 858993459) != 0) return 3;
        if (check_i64(0, 1, INT64_MIN, -5, 1, 63, INT64_C(6148914691236517205), INT64_C(4294967295), INT64_C(4611686018427387904), INT64_C(3689348814741910323)) != 0) return 4;
        if (check_u8(0, 1, UINT8_MAX, 128, 1, 7, 170, 15, 85) != 0) return 5;
        if (check_u16(0, 1, UINT16_MAX, 32768, 1, 15, 43690, 255, 21845) != 0) return 6;
        if (check_u32(0, 1, UINT32_MAX, UINT32_C(2147483648), 1, 31, UINT32_C(2863311530), 65535, UINT32_C(1431655765)) != 0) return 7;
        if (check_u64(0, 1, UINT64_MAX, UINT64_C(9223372036854775808), 1, 63, UINT64_C(12297829382473034410), UINT64_C(4294967295), UINT64_C(6148914691236517205)) != 0) return 8;
        if (check_arrays(3) != 118) return 9;
        return 0;
    }
    if (strcmp(argv[1], "trap_i8_neg") == 0) { (void)trap_i8(-1); return 0; }
    if (strcmp(argv[1], "trap_i8_hi") == 0) { (void)trap_i8(8); return 0; }
    if (strcmp(argv[1], "trap_i64_neg") == 0) { (void)trap_i64(-1); return 0; }
    if (strcmp(argv[1], "trap_i64_hi") == 0) { (void)trap_i64(64); return 0; }
    if (strcmp(argv[1], "trap_u8_hi") == 0) { (void)trap_u8(8); return 0; }
    if (strcmp(argv[1], "trap_u64_hi") == 0) { (void)trap_u64(64); return 0; }
    return 100;
}
"""

GUIDE_HARNESS = r"""#include <stdint.h>
#include <stdlib.h>

uint8_t register_init(void);
uint8_t register_step(uint8_t current, uint8_t mask);
uint8_t ring_sum(void);
int8_t signed_arith(void);
int8_t signed_wrap(void);

void cytlus_trap_handler(void) { _Exit(97); }

int main(void) {
    if (register_init() != 15) return 1;
    if (register_step(0x0Cu, 2u) != 15) return 2;
    if (register_step(0x10u, 2u) != 23) return 3;
    if (ring_sum() != 18) return 4;
    if (signed_arith() != -3) return 5;
    if (signed_wrap() != -128) return 6;
    return 0;
}
"""

TRAP_MODES = (
    "trap_i8_neg",
    "trap_i8_hi",
    "trap_i64_neg",
    "trap_i64_hi",
    "trap_u8_hi",
    "trap_u64_hi",
)


def extract_guide_source(document):
    text = document.read_text(encoding="utf-8")
    tail = text.split("<!-- ctfe-bitwise-guide: registers -->", 1)[1]
    return tail.split("```cytlus\n", 1)[1].split("```", 1)[0]


def check_freestanding_includes(c, label):
    includes = [line.strip() for line in c.splitlines() if line.strip().startswith("#include")]
    if includes != ["#include <stdint.h>", "#include <stdbool.h>"]:
        raise ValueError(f"{label}: unexpected freestanding includes: {includes}")


def check_parity_emission(c, profile):
    for name in PARITY_CTFE_NAMES:
        if name in c:
            raise ValueError(f"parity constant {name} leaked into generated C")
    if not re.search(r"\bcytlus_items\s*\[\s*16\s*\]", c):
        raise ValueError("parity array must use fixed dimension 16")
    if "INT64_MIN" not in c or "UINT64_C(18446744073709551615)" not in c:
        raise ValueError("expected INT64_MIN and UINT64_C for settled 64-bit literals")
    if profile == "freestanding":
        check_freestanding_includes(c, "parity")


def check_guide_emission(c, profile):
    for name in GUIDE_CTFE_NAMES:
        if name in c:
            raise ValueError(f"guide constant {name} leaked into generated C")
    if "cytlus_items[4]" not in c and not re.search(r"\bcytlus_items\s*\[\s*4\s*\]", c):
        raise ValueError("guide buffer must have fixed dimension of four")
    if len(re.findall(r"\b(?:cytlus_)?toggle_flags\s*\(", c)) != 3:
        raise ValueError("expected prototype, definition, and one direct step call without extra CTFE calls")
    if profile == "freestanding":
        check_freestanding_includes(c, "guide")


def run_trap_checks(exe, profile, lane, label):
    expected_exit = 97 if profile == "freestanding" else 43
    expected_stdout = b"CYTLUS_TRAP_HANDLER\n" if profile == "freestanding" else b"CYTLUS_ABORT\n"
    for mode in TRAP_MODES:
        observed = run([exe, mode], lane, f"{label}-{mode}", expected_exit=expected_exit)
        if observed.stdout.replace(b"\r\n", b"\n") != expected_stdout or observed.stderr:
            raise ValueError(
                f"{label}/{mode}: expected stdout={expected_stdout!r}, got {observed.stdout!r}, stderr={observed.stderr!r}"
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument(
        "--negative-control",
        choices=("value", "vla", "startup", "trap", "location"),
    )
    args = parser.parse_args()
    cli = args.compiler.resolve(strict=True)
    document = ROOT / "docs/LANGUAGE_SPEC.md"
    parity_src = ROOT / "tests/const_bitwise_shifts/parity.cyt"

    logs = ROOT / "target/test-logs/const-bitwise-shifts"
    logs.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="matrix-", dir=logs))
    print(folder, flush=True)

    guide_code = extract_guide_source(document)
    guide_cyt = folder / "guide.cyt"
    guide_cyt.write_text(guide_code, encoding="utf-8")

    parity_harness = PARITY_HARNESS
    if args.negative_control == "trap":
        parity_harness = parity_harness.replace("trap_i8(-1)", "trap_i8(0)", 1)
    parity_harness_path = folder / "parity_harness.c"
    parity_harness_path.write_text(parity_harness, encoding="utf-8")

    guide_harness = GUIDE_HARNESS
    if args.negative_control == "value":
        guide_harness = guide_harness.replace("!= 15", "!= 16", 1)
    guide_harness_path = folder / "guide_harness.c"
    guide_harness_path.write_text(guide_harness, encoding="utf-8")

    inputs = [cli, document, parity_src, Path(__file__), ROOT / "tests/result_errdefer/run_integration.py"]
    hashes = {str(path): digest(path) for path in inputs}
    save(folder / "inputs.json", hashes)

    executions = 0
    for profile in ("hosted", "freestanding"):
        flags = ["--freestanding"] if profile == "freestanding" else []
        parity_res = run([cli, *flags, parity_src], folder, f"parity-{profile}")
        if not parity_res.stdout or parity_res.stderr:
            raise ValueError(f"parity transpile failed for {profile}")
        parity_c = parity_res.stdout.decode("utf-8")
        if args.negative_control == "vla":
            parity_c = re.sub(r"\bcytlus_items\s*\[\s*16\s*\]", "cytlus_items[check_arrays(0)]", parity_c, count=1)
        check_parity_emission(parity_c, profile)
        parity_gen = folder / f"parity-{profile}.c"
        parity_gen.write_text(parity_c, encoding="utf-8")

        guide_res = run([cli, *flags, guide_cyt], folder, f"guide-{profile}")
        if not guide_res.stdout or guide_res.stderr:
            raise ValueError(f"guide transpile failed for {profile}")
        guide_c = guide_res.stdout.decode("utf-8")
        if args.negative_control == "vla":
            guide_c = re.sub(r"\bcytlus_items\s*\[\s*4\s*\]", "cytlus_items[register_init()]", guide_c, count=1)
        if args.negative_control == "startup":
            guide_c += "\nstatic int ctfe_startup_leak(void) { return cytlus_toggle_flags(1, 2); }\n"
        check_guide_emission(guide_c, profile)
        guide_gen = folder / f"guide-{profile}.c"
        guide_gen.write_text(guide_c, encoding="utf-8")

        for name in ("gcc", "clang"):
            cc = shutil.which(name)
            if not cc:
                raise RuntimeError(f"missing {name}")
            for std in ("c99", "c11", "c17", "c23"):
                for opt in ("O0", "O2"):
                    lane = folder / f"{profile}-{name}-{std}-{opt}"
                    lane.mkdir()
                    common = [
                        cc,
                        f"-std={std}",
                        f"-{opt}",
                        "-Wall",
                        "-Wextra",
                        "-Werror",
                        "-Wvla",
                        "-pedantic-errors",
                    ]
                    cflags = ["-ffreestanding", "-fno-builtin"] if flags else []

                    p_obj = lane / "parity.o"
                    p_exe = lane / ("parity.exe" if sys.platform == "win32" else "parity")
                    run([*common, *cflags, "-c", parity_gen, "-o", p_obj], lane, "parity-compile")
                    run([*common, parity_harness_path, p_obj, "-o", p_exe], lane, "parity-link")
                    out_p = run([p_exe, "parity"], lane, "parity-run")
                    if out_p.stdout or out_p.stderr:
                        raise ValueError("parity run must produce empty output")
                    run_trap_checks(p_exe, profile, lane, "parity-trap")

                    g_obj = lane / "guide.o"
                    g_exe = lane / ("guide.exe" if sys.platform == "win32" else "guide")
                    run([*common, *cflags, "-c", guide_gen, "-o", g_obj], lane, "guide-compile")
                    run([*common, guide_harness_path, g_obj, "-o", g_exe], lane, "guide-link")
                    out_g = run([g_exe], lane, "guide-run")
                    if out_g.stdout or out_g.stderr:
                        raise ValueError("guide run must produce empty output")
                    executions += 1

        bad = folder / "bad_shift.cyt"
        bad.write_text(
            "// 範囲外シフト位置\nconst BAD: i8 = 1i8 << (4 + 4);\nfn main() -> i32 { return 0; }\n",
            encoding="utf-8",
        )
        rejected = run([cli, *flags, bad], folder, f"{profile}-diagnostic", expected_exit=1)
        message = rejected.stderr.decode("utf-8")
        expected_column = 18 if args.negative_control == "location" else 17
        if (
            rejected.stdout
            or f":2:{expected_column}\n" not in message
            or "constant evaluation shift count out of range" not in message
        ):
            raise ValueError(f"wrong diagnostic or position ({profile}): {message}")

    if executions != 32:
        raise ValueError(f"expected 32 lane configurations, got {executions}")
    if any(digest(path) != hashes[str(path)] for path in inputs):
        raise ValueError("input file mutated during verification")
    save(
        folder / "summary.json",
        {
            "passed": True,
            "configurations": executions,
            "trap_modes": list(TRAP_MODES),
            "guide_anchor": "ctfe-bitwise-guide: registers",
        },
    )
    print("合計: 32 PASS: 32 FAIL: 0 SKIP: 0")


if __name__ == "__main__":
    main()
