#!/usr/bin/env python3
"""io-print 仕様の検証基盤。

1.1 実行環境の確認・最小 C ビルド検証 (env-check)
1.2 開始版固定・バイト比較・自己診断 (baseline-capture / baseline-compare / baseline-selftest)
"""

from __future__ import annotations

import argparse
import base64
import copy
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
EVIDENCE_DIR = REPO_ROOT / "target" / "io-print-evidence"

MINIMAL_C = """\
#include <stdio.h>

int main(void) {
    if (fputs("ok", stdout) == EOF) {
        return 1;
    }
    if (fflush(stdout) != 0) {
        return 2;
    }
    return 0;
}
"""

GCC_CLANG_STDS = ["c99", "c11", "c17", "c23"]
GCC_CLANG_OPTS = ["O0", "O2"]
MSVC_STDS = ["c11"]
MSVC_OPTS = ["Od", "O2"]


def run_cmd(
    cmd: list[str],
    *,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
    timeout: int = 120,
) -> dict[str, Any]:
    proc = subprocess.run(
        cmd,
        cwd=str(cwd) if cwd else None,
        env=env,
        capture_output=True,
        timeout=timeout,
    )
    return {
        "cmd": cmd,
        "returncode": proc.returncode,
        "stdout": proc.stdout.decode("utf-8", errors="replace"),
        "stderr": proc.stderr.decode("utf-8", errors="replace"),
    }


def first_line(text: str) -> str:
    for line in text.splitlines():
        s = line.strip()
        if s:
            return s
    return ""


def find_vswhere() -> Path | None:
    pf86 = os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")
    candidate = Path(pf86) / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
    return candidate if candidate.exists() else None


def load_msvc_env() -> tuple[dict[str, str] | None, str]:
    vswhere = find_vswhere()
    if vswhere is None:
        return None, "vswhere.exe not found"
    res = run_cmd(
        [
            str(vswhere),
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ]
    )
    if res["returncode"] != 0 or not res["stdout"].strip():
        return None, "Visual Studio C++ tools not found"
    install_dir = Path(res["stdout"].strip().splitlines()[0])
    vcvars = install_dir / "VC" / "Auxiliary" / "Build" / "vcvars64.bat"
    if not vcvars.exists():
        return None, f"vcvars64.bat not found at {vcvars}"
    with tempfile.TemporaryDirectory(prefix="io_print_msvc_") as tmp:
        bat = Path(tmp) / "load_vcvars.bat"
        bat.write_text(f'@echo off\r\ncall "{vcvars}" >nul 2>nul\r\nif errorlevel 1 exit /b %errorlevel%\r\nset\r\n', encoding="utf-8")
        env_res = run_cmd(["cmd.exe", "/d", "/c", str(bat)])
    if env_res["returncode"] != 0:
        return None, f"vcvars64.bat failed: {env_res['stderr']}"
    msvc_env: dict[str, str] = {}
    for line in env_res["stdout"].splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            if k.upper() not in ("CL", "_CL_"):
                msvc_env[k] = v
    return msvc_env, str(vcvars)


def find_in_env_path(binary: str, env: dict[str, str] | None) -> str:
    if env is None:
        return shutil.which(binary) or binary
    path_val = ""
    for k, v in env.items():
        if k.upper() == "PATH":
            path_val = v
            break
    return shutil.which(binary, path=path_val) or binary
def compiler_env_for_binary(compiler_bin: str) -> dict[str, str] | None:
    resolved = shutil.which(compiler_bin)
    if not resolved:
        return None
    bin_dir = str(Path(resolved).resolve().parent)
    env = os.environ.copy()
    path_key = next((k for k in env if k.upper() == "PATH"), "PATH")
    env[path_key] = bin_dir + os.pathsep + env.get(path_key, "")
    return env


def probe_tool_version(name: str, cmd: list[str], env: dict[str, str] | None = None) -> dict[str, Any]:
    if shutil.which(cmd[0], path=env.get("PATH") if env else None) is None and not Path(cmd[0]).exists():
        return {"name": name, "available": False, "cmd": cmd, "returncode": None, "version": ""}
    res = run_cmd(cmd, env=env)
    ver = first_line(res["stdout"]) or first_line(res["stderr"])
    return {
        "name": name,
        "available": res["returncode"] == 0,
        "cmd": cmd,
        "returncode": res["returncode"],
        "version": ver,
    }


def detect_wsl_linux_compiler(candidates: list[str]) -> tuple[str | None, str]:
    for cand in candidates:
        res = run_cmd(["wsl", "-e", "bash", "-lc", f"command -v {cand} >/dev/null 2>&1 && {cand} --version | head -n 1"])
        if res["returncode"] == 0 and res["stdout"].strip():
            return cand, first_line(res["stdout"])
    return None, ""


def win_to_wsl_path(p: Path) -> str:
    res = run_cmd(["wsl", "-e", "wslpath", "-a", "-u", str(p)])
    if res["returncode"] != 0:
        raise RuntimeError(f"wslpath failed for {p}: {res['stderr']}")
    return res["stdout"].strip()


def check_gcc_clang_matrix(
    *,
    os_label: str,
    compiler_label: str,
    compiler_bin: str,
    use_wsl: bool,
    work_dir: Path,
) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    src_path = work_dir / f"minimal_{os_label}_{compiler_label}.c"
    src_path.write_text(MINIMAL_C, encoding="utf-8", newline="\n")

    for std in GCC_CLANG_STDS:
        for opt in GCC_CLANG_OPTS:
            exe_name = f"minimal_{os_label}_{compiler_label}_{std}_{opt}" + ("" if use_wsl else ".exe")
            exe_path = work_dir / exe_name
            if use_wsl:
                wsl_src = win_to_wsl_path(src_path)
                wsl_exe = win_to_wsl_path(exe_path)
                build_cmd = [
                    "wsl",
                    "-e",
                    compiler_bin,
                    f"-std={std}",
                    f"-{opt}",
                    "-Wall",
                    "-Wextra",
                    "-Wpedantic",
                    "-Wunused",
                    "-Werror",
                    wsl_src,
                    "-o",
                    wsl_exe,
                ]
                run_exec_cmd = ["wsl", "-e", wsl_exe]
            else:
                build_cmd = [
                    compiler_bin,
                    f"-std={std}",
                    f"-{opt}",
                    "-Wall",
                    "-Wextra",
                    "-Wpedantic",
                    "-Wunused",
                    "-Werror",
                    str(src_path),
                    "-o",
                    str(exe_path),
                ]
                run_exec_cmd = [str(exe_path)]

            build_env = None if use_wsl else compiler_env_for_binary(compiler_bin)
            build_res = run_cmd(build_cmd, env=build_env)
            exec_res = None
            passed = False
            if build_res["returncode"] == 0:
                exec_res = run_cmd(run_exec_cmd, env=build_env)
                passed = exec_res["returncode"] == 0 and exec_res["stdout"] == "ok" and exec_res["stderr"] == ""

            results.append(
                {
                    "os": os_label,
                    "compiler": compiler_label,
                    "std": std,
                    "opt": opt,
                    "passed": passed,
                    "build_cmd": build_cmd,
                    "build_rc": build_res["returncode"],
                    "build_stderr": build_res["stderr"].strip(),
                    "run_cmd": run_exec_cmd,
                    "run_rc": exec_res["returncode"] if exec_res else None,
                    "run_stdout": exec_res["stdout"] if exec_res else None,
                    "run_stderr": exec_res["stderr"] if exec_res else None,
                }
            )
    return results


def check_msvc_matrix(*, msvc_env: dict[str, str], work_dir: Path) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    src_path = work_dir / "minimal_windows_msvc.c"
    src_path.write_text(MINIMAL_C, encoding="utf-8", newline="\n")

    for std in MSVC_STDS:
        for opt in MSVC_OPTS:
            exe_path = work_dir / f"minimal_windows_msvc_{std}_{opt}.exe"
            obj_path = work_dir / f"minimal_windows_msvc_{std}_{opt}.obj"
            cl_bin = find_in_env_path("cl.exe", msvc_env)
            build_cmd = [
                cl_bin,
                "/nologo",
                "/TC",
                f"/std:{std}",
                f"/{opt}",
                "/W4",
                "/WX",
                "/utf-8",
                f"/Fo:{obj_path}",
                f"/Fe:{exe_path}",
                str(src_path),
            ]
            build_res = run_cmd(build_cmd, env=msvc_env, cwd=work_dir)
            exec_res = None
            passed = False
            if build_res["returncode"] == 0:
                exec_res = run_cmd([str(exe_path)], env=msvc_env)
                passed = exec_res["returncode"] == 0 and exec_res["stdout"] == "ok" and exec_res["stderr"] == ""
            results.append(
                {
                    "os": "windows",
                    "compiler": "msvc",
                    "std": std,
                    "opt": opt,
                    "passed": passed,
                    "build_cmd": build_cmd,
                    "build_rc": build_res["returncode"],
                    "build_stderr": (build_res["stdout"] + "\n" + build_res["stderr"]).strip(),
                    "run_cmd": [str(exe_path)],
                    "run_rc": exec_res["returncode"] if exec_res else None,
                    "run_stdout": exec_res["stdout"] if exec_res else None,
                    "run_stderr": exec_res["stderr"] if exec_res else None,
                }
            )
    return results


def cmd_env_check(args: argparse.Namespace) -> int:
    EVIDENCE_DIR.mkdir(parents=True, exist_ok=True)
    out_path = Path(args.output) if args.output else (EVIDENCE_DIR / "env-check.json")
    out_path.parent.mkdir(parents=True, exist_ok=True)

    is_windows = platform.system() == "Windows"
    tools: list[dict[str, Any]] = []
    missing: list[str] = []

    tools.append(probe_tool_version("rustc", ["rustc", "--version"]))
    tools.append(probe_tool_version("cargo", ["cargo", "--version"]))
    tools.append(
        {
            "name": "python",
            "available": True,
            "cmd": [sys.executable, "--version"],
            "returncode": 0,
            "version": f"Python {platform.python_version()} ({sys.executable})",
        }
    )
    tools.append(probe_tool_version("pwsh", ["pwsh", "--version"]))
    if is_windows:
        tools.append(probe_tool_version("win_gcc", ["gcc", "--version"]))
        tools.append(probe_tool_version("win_clang", ["clang", "--version"]))
        msvc_env, msvc_note = load_msvc_env()
        if msvc_env is not None:
            cl_bin = find_in_env_path("cl.exe", msvc_env)
            cl_res = run_cmd([cl_bin], env=msvc_env)
            ucrt_ver = next((v for k, v in msvc_env.items() if k.upper() in ("UNIVERSALCRTVERSION", "WINDOWSSDKVERSION")), "")
            tools.append(
                {
                    "name": "win_msvc",
                    "available": True,
                    "cmd": [cl_bin],
                    "returncode": cl_res["returncode"],
                    "version": f"{first_line(cl_res['stderr'])} | UCRT={ucrt_ver}",
                }
            )
        else:
            tools.append({"name": "win_msvc", "available": False, "cmd": ["cl.exe"], "returncode": None, "version": msvc_note})
            missing.append("windows/msvc")

        wsl_gcc, wsl_gcc_ver = detect_wsl_linux_compiler(["gcc"])
        tools.append(
            {
                "name": "linux_gcc",
                "available": wsl_gcc is not None,
                "cmd": ["wsl", "-e", wsl_gcc or "gcc", "--version"],
                "returncode": 0 if wsl_gcc else 1,
                "version": wsl_gcc_ver,
            }
        )
        if wsl_gcc is None:
            missing.append("linux/gcc")

        wsl_clang, wsl_clang_ver = detect_wsl_linux_compiler(["clang-18", "clang"])
        tools.append(
            {
                "name": "linux_clang",
                "available": wsl_clang is not None,
                "cmd": ["wsl", "-e", wsl_clang or "clang-18", "--version"],
                "returncode": 0 if wsl_clang else 1,
                "version": wsl_clang_ver,
            }
        )
        if wsl_clang is None:
            missing.append("linux/clang")
    else:
        msvc_env = None
        wsl_gcc = None
        wsl_clang = None
        tools.append(probe_tool_version("linux_gcc", ["gcc", "--version"]))
        tools.append(probe_tool_version("linux_clang", ["clang-18", "--version"]))

    matrix: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(prefix="io_print_env_") as tmp:
        work_dir = Path(tmp)
        if is_windows:
            if shutil.which("gcc"):
                matrix.extend(
                    check_gcc_clang_matrix(
                        os_label="windows", compiler_label="gcc", compiler_bin="gcc", use_wsl=False, work_dir=work_dir
                    )
                )
            else:
                missing.append("windows/gcc")
            if shutil.which("clang"):
                matrix.extend(
                    check_gcc_clang_matrix(
                        os_label="windows", compiler_label="clang", compiler_bin="clang", use_wsl=False, work_dir=work_dir
                    )
                )
            else:
                missing.append("windows/clang")
            if msvc_env is not None:
                matrix.extend(check_msvc_matrix(msvc_env=msvc_env, work_dir=work_dir))
            if wsl_gcc is not None:
                matrix.extend(
                    check_gcc_clang_matrix(
                        os_label="linux", compiler_label="gcc", compiler_bin=wsl_gcc, use_wsl=True, work_dir=work_dir
                    )
                )
            if wsl_clang is not None:
                matrix.extend(
                    check_gcc_clang_matrix(
                        os_label="linux", compiler_label="clang", compiler_bin=wsl_clang, use_wsl=True, work_dir=work_dir
                    )
                )
        else:
            if shutil.which("gcc"):
                matrix.extend(
                    check_gcc_clang_matrix(
                        os_label="linux", compiler_label="gcc", compiler_bin="gcc", use_wsl=False, work_dir=work_dir
                    )
                )
            clang_bin = shutil.which("clang-18") or shutil.which("clang")
            if clang_bin:
                matrix.extend(
                    check_gcc_clang_matrix(
                        os_label="linux", compiler_label="clang", compiler_bin=clang_bin, use_wsl=False, work_dir=work_dir
                    )
                )

    failed = [m for m in matrix if not m["passed"]]
    report = {
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "host_platform": platform.platform(),
        "tools": tools,
        "missing_configurations": missing,
        "matrix_total": len(matrix),
        "matrix_passed": len(matrix) - len(failed),
        "matrix_failed": len(failed),
        "matrix": matrix,
    }
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")

    print(f"env-check: {report['matrix_passed']}/{report['matrix_total']} configurations passed, missing={missing}")
    print(f"saved: {out_path}")
    for m in failed:
        print(f"  FAIL {m['os']}/{m['compiler']} {m['std']} {m['opt']}: build_rc={m['build_rc']} run_rc={m['run_rc']} {m['build_stderr']}")
    return 0 if not failed and not missing else 1


def run_cmd_bytes(
    cmd: list[str],
    *,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
    timeout: int = 120,
) -> dict[str, Any]:
    proc = subprocess.run(
        cmd,
        cwd=str(cwd) if cwd else None,
        env=env,
        capture_output=True,
        timeout=timeout,
    )
    return {
        "cmd": cmd,
        "returncode": proc.returncode,
        "stdout": proc.stdout,
        "stderr": proc.stderr,
    }


def encode_bytes_record(data: bytes) -> dict[str, Any]:
    return {
        "len": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "b64": base64.b64encode(data).decode("ascii"),
    }


def decode_bytes_record(rec: dict[str, Any]) -> bytes:
    raw = base64.b64decode(rec["b64"].encode("ascii"))
    if len(raw) != rec["len"] or hashlib.sha256(raw).hexdigest() != rec["sha256"]:
        raise ValueError("corrupted bytes record")
    return raw


def git_rev_head() -> str:
    res = run_cmd(["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"])
    return res["stdout"].strip() if res["returncode"] == 0 else "unknown"


def build_cytlusc() -> Path:
    res = run_cmd(["cargo", "build", "--bin", "cytlusc"], cwd=REPO_ROOT, timeout=300)
    if res["returncode"] != 0:
        raise RuntimeError(f"cargo build --bin cytlusc failed:\n{res['stderr']}")
    exe_name = "cytlusc.exe" if platform.system() == "Windows" else "cytlusc"
    exe = REPO_ROOT / "target" / "debug" / exe_name
    if not exe.exists():
        raise RuntimeError(f"cytlusc binary not found at {exe}")
    return exe


BASELINE_CASES: list[dict[str, Any]] = [
    {
        "id": "non_io_hello",
        "files": {
            "main.cyt": (
                "fn add(x: i32, y: i32) -> i32 {\n"
                "    return x + y;\n"
                "}\n"
                "fn main() -> i32 {\n"
                "    return add(10, 20);\n"
                "}\n"
            )
        },
        "entry": "main.cyt",
        "freestanding": False,
        "emit_header": False,
        "expect_ok": True,
    },
    {
        "id": "non_io_header",
        "files": {
            "main.cyt": (
                "#[export] fn add_exported(a: i32, b: i32) -> i32 {\n"
                "    return a + b;\n"
                "}\n"
                "fn main() -> i32 {\n"
                "    return add_exported(1, 2);\n"
                "}\n"
            )
        },
        "entry": "main.cyt",
        "freestanding": False,
        "emit_header": True,
        "expect_ok": True,
    },
    {
        "id": "local_io_override",
        "files": {
            "io.cyt": "pub fn ping() -> i32 {\n    return 7;\n}\n",
            "main.cyt": "import io;\nfn main() -> i32 {\n    return io.ping();\n}\n",
        },
        "entry": "main.cyt",
        "freestanding": False,
        "emit_header": False,
        "expect_ok": True,
    },
    {
        "id": "local_io_missing_fn",
        "files": {
            "io.cyt": "pub fn ping() -> i32 {\n    return 7;\n}\n",
            "main.cyt": "import io;\nfn main() -> i32 {\n    return io.missing();\n}\n",
        },
        "entry": "main.cyt",
        "freestanding": False,
        "emit_header": False,
        "expect_ok": False,
    },
    {
        "id": "freestanding_non_io",
        "files": {
            "main.cyt": "fn main() -> i32 {\n    return 0;\n}\n",
        },
        "entry": "main.cyt",
        "freestanding": True,
        "emit_header": False,
        "expect_ok": True,
    },
    {
        "id": "freestanding_import_io",
        "files": {
            "main.cyt": "import io;\nfn main() -> i32 {\n    return 0;\n}\n",
        },
        "entry": "main.cyt",
        "freestanding": True,
        "emit_header": False,
        "expect_ok": False,
    },
    {
        "id": "bundled_bytes_control",
        "files": {
            "main.cyt": (
                "import bytes;\n"
                "fn main() -> i32 {\n"
                "    let mut buf: [u8; 4] = [0, 0, 0, 0];\n"
                "    bytes.fill(&mut buf, 42);\n"
                "    return buf[0] as i32;\n"
                "}\n"
            ),
        },
        "entry": "main.cyt",
        "freestanding": False,
        "emit_header": False,
        "expect_ok": True,
    },
]


def normalize_case_stderr(raw: bytes, case_dir: Path) -> bytes:
    """Normalize ephemeral temp directory prefix in diagnostics while preserving exact bytes elsewhere."""
    prefix_win = str(case_dir).encode("utf-8")
    prefix_posix = str(case_dir).replace("\\", "/").encode("utf-8")
    out = raw.replace(prefix_win, b"<CASE_DIR>").replace(prefix_posix, b"<CASE_DIR>")
    return out


def capture_baseline_cases(cytlusc: Path) -> dict[str, Any]:
    cases_out: dict[str, Any] = {}
    with tempfile.TemporaryDirectory(prefix="io_print_base_") as tmp:
        root = Path(tmp)
        for spec in BASELINE_CASES:
            case_dir = root / spec["id"]
            case_dir.mkdir(parents=True, exist_ok=True)
            for rel, content in spec["files"].items():
                p = case_dir / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(content, encoding="utf-8", newline="\n")

            cmd = [str(cytlusc)]
            if spec["freestanding"]:
                cmd.append("--freestanding")
            cmd.append(str(case_dir / spec["entry"]))
            hdr_file = case_dir / "cytlus_exports.h"
            if spec["emit_header"]:
                cmd.extend(["--emit-header", str(hdr_file)])

            res = run_cmd_bytes(cmd)
            ok = res["returncode"] == 0
            if ok != spec["expect_ok"]:
                raise RuntimeError(
                    f"baseline case {spec['id']} expected ok={spec['expect_ok']}, got rc={res['returncode']}\n"
                    f"stderr={res['stderr'].decode('utf-8', errors='replace')}"
                )

            header_rec: dict[str, Any] | None = None
            if spec["emit_header"]:
                if hdr_file.exists():
                    header_rec = encode_bytes_record(hdr_file.read_bytes())

            cases_out[spec["id"]] = {
                "config": {
                    "freestanding": spec["freestanding"],
                    "emit_header": spec["emit_header"],
                    "entry": spec["entry"],
                    "files": spec["files"],
                },
                "returncode": res["returncode"],
                "stdout": encode_bytes_record(res["stdout"]),
                "stderr": encode_bytes_record(normalize_case_stderr(res["stderr"], case_dir)),
                "header": header_rec,
            }

    return {
        "schema_version": 1,
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "revision": git_rev_head(),
        "host_platform": platform.platform(),
        "cases": cases_out,
    }


def compare_baseline_snapshots(expected: dict[str, Any], actual: dict[str, Any]) -> list[str]:
    diffs: list[str] = []
    exp_cases = expected.get("cases", {})
    act_cases = actual.get("cases", {})

    for cid in sorted(set(exp_cases.keys()) | set(act_cases.keys())):
        if cid not in act_cases:
            diffs.append(f"MISSING case in actual: {cid}")
            continue
        if cid not in exp_cases:
            diffs.append(f"UNEXPECTED extra case in actual: {cid}")
            continue
        ec = exp_cases[cid]
        ac = act_cases[cid]
        if ec["returncode"] != ac["returncode"]:
            diffs.append(f"{cid}: returncode mismatch expected={ec['returncode']} actual={ac['returncode']}")
        for field in ("stdout", "stderr"):
            eb = decode_bytes_record(ec[field])
            ab = decode_bytes_record(ac[field])
            if eb != ab:
                diffs.append(
                    f"{cid}: {field} byte mismatch expected_len={len(eb)}({ec[field]['sha256'][:12]}) "
                    f"actual_len={len(ab)}({ac[field]['sha256'][:12]})"
                )
        eh = ec.get("header")
        ah = ac.get("header")
        if (eh is None) != (ah is None):
            diffs.append(f"{cid}: header presence mismatch expected={eh is not None} actual={ah is not None}")
        elif eh is not None and ah is not None:
            eb = decode_bytes_record(eh)
            ab = decode_bytes_record(ah)
            if eb != ab:
                diffs.append(
                    f"{cid}: header byte mismatch expected_len={len(eb)}({eh['sha256'][:12]}) "
                    f"actual_len={len(ab)}({ah['sha256'][:12]})"
                )
    return diffs


def cmd_baseline_capture(args: argparse.Namespace) -> int:
    EVIDENCE_DIR.mkdir(parents=True, exist_ok=True)
    out_path = Path(args.output) if args.output else (EVIDENCE_DIR / "baseline.json")
    if out_path.exists() and not args.force:
        print(f"ERROR: baseline already exists at {out_path}. Refusing to overwrite without --force.", file=sys.stderr)
        return 2
    cytlusc = build_cytlusc()
    snap = capture_baseline_cases(cytlusc)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(snap, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
    print(f"baseline-capture: {len(snap['cases'])} cases saved at rev {snap['revision'][:8]} -> {out_path}")
    return 0


def cmd_baseline_compare(args: argparse.Namespace) -> int:
    base_path = Path(args.baseline) if args.baseline else (EVIDENCE_DIR / "baseline.json")
    if not base_path.exists():
        print(f"ERROR: baseline not found at {base_path}", file=sys.stderr)
        return 2
    expected = json.loads(base_path.read_text(encoding="utf-8"))
    cytlusc = build_cytlusc()
    actual = capture_baseline_cases(cytlusc)
    diffs = compare_baseline_snapshots(expected, actual)
    if diffs:
        print(f"baseline-compare: FAILED ({len(diffs)} diffs)")
        for d in diffs:
            print(f"  - {d}")
        return 1
    print(f"baseline-compare: PASS ({len(actual['cases'])} cases byte-identical to rev {expected['revision'][:8]})")
    return 0


def cmd_baseline_selftest(args: argparse.Namespace) -> int:
    base_path = Path(args.baseline) if args.baseline else (EVIDENCE_DIR / "baseline.json")
    if not base_path.exists():
        print(f"ERROR: baseline not found at {base_path}", file=sys.stderr)
        return 2
    expected = json.loads(base_path.read_text(encoding="utf-8"))
    cytlusc = build_cytlusc()
    actual = capture_baseline_cases(cytlusc)

    # 1) Same revision must match
    diffs_same = compare_baseline_snapshots(expected, actual)
    if diffs_same:
        print(f"selftest FAIL: same revision differed: {diffs_same}", file=sys.stderr)
        return 1

    # 2) 1-byte mutation in stdout must be detected
    mutated = copy.deepcopy(actual)
    orig_bytes = decode_bytes_record(mutated["cases"]["non_io_hello"]["stdout"])
    flipped = bytes([orig_bytes[0] ^ 0x01]) + orig_bytes[1:]
    mutated["cases"]["non_io_hello"]["stdout"] = encode_bytes_record(flipped)
    diffs_mut = compare_baseline_snapshots(expected, mutated)
    if not diffs_mut:
        print("selftest FAIL: 1-byte mutation was not detected", file=sys.stderr)
        return 1

    # 3) Missing case must be detected
    missing_case = copy.deepcopy(actual)
    del missing_case["cases"]["freestanding_non_io"]
    diffs_miss = compare_baseline_snapshots(expected, missing_case)
    if not diffs_miss or not any("MISSING case" in d for d in diffs_miss):
        print("selftest FAIL: missing case was not detected", file=sys.stderr)
        return 1

    # 4) Separate raw stdout/stderr capture check (including NUL, LF, CRLF)
    probe = run_cmd_bytes(
        [
            sys.executable,
            "-c",
            r'import sys; sys.stdout.buffer.write(b"a\x00\nb\r\n"); sys.stderr.buffer.write(b"e\x00\n")',
        ]
    )
    if probe["returncode"] != 0 or probe["stdout"] != b"a\x00\nb\r\n" or probe["stderr"] != b"e\x00\n":
        print(f"selftest FAIL: raw stdout/stderr capture mismatch: {probe}", file=sys.stderr)
        return 1

    print(
        "baseline-selftest: PASS "
        f"(same=0 diffs, 1-byte-mutation={len(diffs_mut)} diff, missing-case={len(diffs_miss)} diff, raw-io=ok)"
    )
    return 0


def cmd_suite(args: argparse.Namespace) -> int:
    import suite
    return suite.main(args)


def main() -> int:
    parser = argparse.ArgumentParser(description="io-print verification harness")
    sub = parser.add_subparsers(dest="command", required=True)

    p_env = sub.add_parser("env-check", help="Check toolchains and minimal C build matrix")
    p_env.add_argument("--output", help="Output JSON path")
    p_env.set_defaults(func=cmd_env_check)

    p_cap = sub.add_parser("baseline-capture", help="Capture baseline artifacts for non-io/local/freestanding cases")
    p_cap.add_argument("--output", help="Output baseline JSON path")
    p_cap.add_argument("--force", action="store_true", help="Overwrite existing baseline file")
    p_cap.set_defaults(func=cmd_baseline_capture)

    p_cmp = sub.add_parser("baseline-compare", help="Compare current cytlusc outputs against saved baseline")
    p_cmp.add_argument("--baseline", help="Baseline JSON path")
    p_cmp.set_defaults(func=cmd_baseline_compare)

    p_self = sub.add_parser("baseline-selftest", help="Verify baseline comparison detects 1-byte mutation and missing cases")
    p_self.add_argument("--baseline", help="Baseline JSON path")
    p_self.set_defaults(func=cmd_baseline_selftest)

    suite = sub.add_parser("suite", help="Run the native io-print matrix and documentation")
    suite.add_argument("--evidence-dir", type=Path)
    suite.add_argument("--include-wsl", action="store_true")
    suite.set_defaults(func=cmd_suite)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
