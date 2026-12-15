#!/usr/bin/env python3
"""io-print 仕様の検証基盤。

1.1 実行環境の確認・最小 C ビルド検証 (env-check)
"""

from __future__ import annotations

import argparse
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


def main() -> int:
    parser = argparse.ArgumentParser(description="io-print verification harness")
    sub = parser.add_subparsers(dest="command", required=True)

    p_env = sub.add_parser("env-check", help="Check toolchains and minimal C build matrix")
    p_env.add_argument("--output", help="Output JSON path")
    p_env.set_defaults(func=cmd_env_check)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
