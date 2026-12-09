[CmdletBinding()]
param([switch]$NegativeControls)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$logs = Join-Path $root 'target/test-logs/compound-assignment'
$run = Join-Path $logs "compat-$([guid]::NewGuid().ToString('N'))"
$startTree = Join-Path $root 'target/wt-ca-base'
$startCommit = 'ddfefb25a7d1d36c7f179c460d318d25b49eccea'

function Invoke-CompatCommand([string]$Name, [string]$Program, [string[]]$Arguments, [string]$Directory) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Program -ArgumentList $Arguments -WorkingDirectory $Directory -LogDirectory $run -TimeoutMilliseconds 300000
    if (-not $result.Started -or $result.StartError -or $result.TimedOut -or $result.ExitCode -ne 0) {
        throw "$Name failed (started=$($result.Started) timeout=$($result.TimedOut) exit=$($result.ExitCode)); logs=$run"
    }
    return $result.StdoutText
}

function Build-CompatCompiler([string]$Name, [string]$Directory, [string[]]$TargetArgs = @()) {
    $arguments = @('build', '--locked', '--offline', '--bin', 'cytlusc', '--message-format=json-render-diagnostics') + $TargetArgs
    $output = Invoke-CompatCommand $Name 'cargo' $arguments $Directory
    return Get-CytlusCargoExecutable $output
}

$compatRunner = @'
"""Compare byte-preserving CLI observations from the two Cargo executables."""

import argparse
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import subprocess
import sys
from uuid import uuid4


def digest(data):
    return sha256(data).hexdigest()


def log_directory(path):
    # Keep the original per-case layout even in deeply nested Windows worktrees.
    if sys.platform != "win32":
        return path
    absolute = str(path.resolve())
    if absolute.startswith("\\\\?\\"):
        return Path(absolute)
    if absolute.startswith("\\\\"):
        return Path("\\\\?\\UNC\\" + absolute[2:])
    return Path("\\\\?\\" + absolute)


def read_input(root, path, hashes):
    if not re.fullmatch(r"(?:examples|tests)/(?:[a-zA-Z0-9_.-]+/)*[a-zA-Z0-9_.-]+\.(?:cyt|c)", path):
        raise ValueError(f"invalid inventory input path: {path}")
    if any(part in {".", ".."} for part in path.split("/")):
        raise ValueError(f"invalid inventory input path: {path}")
    source = root / path
    if not source.is_file():
        raise ValueError(f"missing input: {path}")
    data = source.read_bytes()
    actual = digest(data)
    if actual not in hashes:
        raise ValueError(f"input hash mismatch: {path} (SHA-256 {actual})")
    # Keep line endings stable in rejection diagnostics across Git checkout settings.
    return data if actual == hashes[0] else data.replace(b"\r\n", b"\n")


def stage_inputs(root, files, directory=None):
    for path, hashes in files.items():
        data = read_input(root, path, hashes)
        if directory is not None:
            output = directory / path
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_bytes(data)


def run_compiler(executable, directory, path, profile):
    flags = ["--freestanding"] if profile == "freestanding" else []
    child = subprocess.run(
        [executable, *flags, path], cwd=directory, capture_output=True, timeout=30
    )
    if (child.returncode, bool(child.stdout), bool(child.stderr)) not in {
        (0, True, False), (1, False, True), (1, True, True)
    }:
        raise ValueError(
            f"invalid compiler result: {path} [{profile}], exit {child.returncode}, "
            f"stderr={child.stderr[:300]!r}"
        )
    return child.returncode, child.stdout, child.stderr


def save_result(directory, result):
    code, stdout, stderr = result
    directory.mkdir(parents=True)
    (directory / "exit.txt").write_bytes(f"{code}\n".encode("ascii"))
    (directory / "generated.c").write_bytes(stdout if code == 0 else b"")
    (directory / "stdout.log").write_bytes(stdout if code != 0 else b"")
    (directory / "stderr.log").write_bytes(stderr)


def load_result(directory):
    exit_bytes, generated, stdout, stderr = (
        (directory / name).read_bytes()
        for name in ("exit.txt", "generated.c", "stdout.log", "stderr.log")
    )
    if exit_bytes == b"0\n" and generated and not stdout and not stderr:
        return 0, generated, stderr
    if exit_bytes == b"1\n" and not generated and stderr:
        return 1, stdout, stderr
    raise ValueError(f"corrupt compatibility observation: {directory}")


def result_hashes(result):
    code, stdout, stderr = result
    return [code, digest(stdout), digest(stderr)]


def result_directory(root, case):
    path, profile = case
    return root / path / profile


def baseline(directory, identity, cases, executable, inputs):
    manifest_path = directory / "manifest.json"
    try:
        manifest = json.loads(manifest_path.read_bytes())
        if manifest["identity"] == identity and re.fullmatch(r"[a-f0-9]{32}", manifest["generation"]):
            generation = directory / manifest["generation"]
            results = {case: load_result(result_directory(generation, case)) for case in cases}
            if manifest["observations"] == [result_hashes(results[case]) for case in cases]:
                print(f"Reused start baseline: {generation}")
                return results
    except (OSError, ValueError, KeyError, TypeError):
        pass

    generation = directory / uuid4().hex
    results = {}
    for case in cases:
        result = run_compiler(executable, inputs, *case)
        save_result(result_directory(generation, case), result)
        results[case] = result

    manifest = {
        "identity": identity,
        "generation": generation.name,
        "observations": [result_hashes(results[case]) for case in cases],
    }
    # Publish only a complete generation. Readers can keep using the previous generation.
    temporary_manifest = directory / f"{generation.name}.json"
    temporary_manifest.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    temporary_manifest.replace(manifest_path)
    print(f"Generated start baseline: {generation}")
    return results


def assert_compatible(case, old, new, expected=None):
    path, profile = case
    label = f"{path} [{profile}]"
    if expected is not None:
        code, stdout, stderr = new
        diagnostics = stdout if code != 0 else b""
        if old[0] != 1:
            raise ValueError(f"expected change listed for an accepted start input: {label}")
        if old == new:
            raise ValueError(f"expected change did not occur: {label}")
        if (code, diagnostics, stderr) != (
            expected["exit_code"], expected["stdout"].encode("utf-8"), expected["stderr"].encode("utf-8")
        ):
            raise ValueError(f"expected diagnostic or exit code did not match: {label}")
        return

    if old[0] != new[0]:
        raise ValueError(f"exit code changed: {label} ({old[0]} -> {new[0]})")
    if old[0] == 0 and old[1] != new[1]:
        raise ValueError(f"generated C differs: {label}")
    if old[1:] != new[1:]:
        raise ValueError(f"diagnostics differ: {label}")


def expect_failure(message, check, *args):
    try:
        check(*args)
    except ValueError as error:
        if str(error).startswith(message):
            print(f"EXPECTED FAIL {error}")
            return
        raise
    raise ValueError(f"negative control was accepted: {message}")


def run_negative_controls(run, results, files, inputs):
    case, result = next((case, result) for case, result in results.items() if result[0] == 0)
    path, _ = case
    directory = run / "negative-controls"
    data = result[1]
    changed_c = bytes([data[0] ^ 1]) + data[1:]
    mutated = result_directory(directory / "changed-C", case)
    save_result(mutated, (0, changed_c, result[2]))
    expect_failure("generated C differs:", assert_compatible, case, result, load_result(mutated))

    selected = {path: files[path]}
    altered_input = directory / "inputs"
    expect_failure("missing input:", stage_inputs, altered_input, selected)
    bad_file = altered_input / path
    bad_file.parent.mkdir(parents=True)
    original_input = (inputs / path).read_bytes()
    bad_file.write_bytes(bytes([original_input[0] ^ 1]) + original_input[1:])
    expect_failure("input hash mismatch:", stage_inputs, altered_input, selected)
    print("PASS compound-assignment compatibility negative controls (3/3 detected)")


def compare(root, start, current, logs, run, negative_controls):
    inventory_path = root / "tests/compound_assignment/compat/inventory.json"
    inventory_bytes = inventory_path.read_bytes()
    inventory = json.loads(inventory_bytes)
    profiles = inventory["profiles"]
    files = inventory["files"]
    entries = inventory["entries"]
    if profiles != ["hosted", "freestanding"] or not entries:
        raise ValueError("inventory must contain entries for hosted and freestanding")
    used = {path for entry, support in entries.items() for path in (entry, *support)}
    if used != files.keys():
        raise ValueError("inventory file hashes do not match its entries and support files")
    cases = list(product(entries, profiles))
    expected = {}
    for change in inventory["expected_changes"]:
        case = change["path"], change["profile"]
        if case not in cases or case in expected or type(change["exit_code"]) is not int:
            raise ValueError(f"invalid or duplicate expected change: {case}")
        expected[case] = change

    output = log_directory(run)
    inputs = run / "inputs"
    stage_inputs(root, files, output / "inputs")
    identity = {
        "format": 1,
        "manifest_sha256": digest(inventory_bytes),
        "start_commit": inventory["start_commit"],
        "start_compiler_sha256": digest(start.read_bytes()),
    }
    start_results = baseline(log_directory(logs) / "compat-baseline", identity, cases, start, inputs)
    failures = 0
    for case, old in start_results.items():
        new = run_compiler(current, inputs, *case)
        save_result(result_directory(output / "current", case), new)
        try:
            assert_compatible(case, old, new, expected.get(case))
        except ValueError as error:
            print(f"FAIL {error}")
            failures += 1
    stage_inputs(root, files)
    if inventory_path.read_bytes() != inventory_bytes:
        raise ValueError("inventory changed during comparison")
    if failures:
        print(f"FAIL compound-assignment compatibility: {failures}/{len(cases)} changed; logs={run}")
        return 1
    accepted = sum(result[0] == 0 for result in start_results.values())
    print(
        f"PASS compound-assignment compatibility: {len(cases)} cases, "
        f"start accepted={accepted}, rejected={len(cases) - accepted}; logs={run}"
    )
    if negative_controls:
        run_negative_controls(output, start_results, files, output / "inputs")
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("root", "start", "current", "logs", "run"):
        parser.add_argument(argument, type=Path)
    parser.add_argument("--negative-controls", action="store_true")
    args = parser.parse_args()
    try:
        sys.exit(compare(args.root, args.start, args.current, args.logs, args.run, args.negative_controls))
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as error:
        sys.exit(f"FAIL compound-assignment compatibility: {error}; logs={args.run}")
'@

try {
    Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CapturedCommand.psm1")) -Force
    Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CargoArtifact.psm1")) -Force
    $inventory = Get-Content -LiteralPath "$PSScriptRoot/compat/inventory.json" -Raw -Encoding utf8 | ConvertFrom-Json
    if ($inventory.start_commit -cne $startCommit) { throw "inventory start commit must be $startCommit" }
    if (-not (Test-Path -LiteralPath "$startTree/.git")) {
        $null = Invoke-CompatCommand 'worktree-add' 'git' @('worktree', 'add', '--detach', 'target/wt-ca-base', $startCommit) $root
    }
    $treeTop = (Invoke-CompatCommand 'start-root' 'git' @('rev-parse', '--show-toplevel') $startTree).Trim()
    $head = (Invoke-CompatCommand 'start-head' 'git' @('rev-parse', 'HEAD') $startTree).Trim()
    if ([IO.Path]::GetFullPath($treeTop) -ne $startTree -or $head -cne $startCommit) {
        throw "expected start worktree $startTree at $startCommit; observed $treeTop at $head"
    }
    $dirty = Invoke-CompatCommand 'start-status' 'git' @('status', '--porcelain', '--untracked-files=all', '--',
        'src', 'Cargo.toml', 'Cargo.lock', 'build.rs', '.cargo', 'rust-toolchain', 'rust-toolchain.toml') $startTree
    if ($dirty.Trim()) { throw "start worktree has compiler source or build configuration changes; logs=$run" }

    $suffix = if ($IsWindows) { '.exe' } else { '' }
    $start = Join-Path $startTree "target/debug/cytlusc$suffix"
    if (-not (Test-Path -LiteralPath $start -PathType Leaf)) {
        $start = Build-CompatCompiler 'start-build' $startTree @('--target-dir', (Join-Path $startTree 'target'))
    } elseif ((Get-FileHash -LiteralPath $start -Algorithm SHA256).Hash -ne $inventory.start_compiler_sha256) {
        # The unrecognized default artifact could have been replaced independently of Cargo.
        $start = Build-CompatCompiler 'start-build' $startTree @('--target-dir', (Join-Path $startTree 'target/compat-start-build'))
    }
    $current = Build-CompatCompiler 'current-build' $root @('--target-dir', (Join-Path $root 'target'))
    if ([IO.Path]::GetFullPath($current) -eq [IO.Path]::GetFullPath($start)) {
        throw "the current Cargo build reported the start compiler path; logs=$run"
    }
    $python = Get-Command python3 -CommandType Application -ErrorAction Stop | Select-Object -First 1
    $arguments = @('-X', 'utf8', '-B', '-c', $compatRunner, $root, $start, $current, $logs, $run)
    if ($NegativeControls) { $arguments += '--negative-controls' }
    & $python.Source @arguments
    exit $LASTEXITCODE
} catch {
    Write-Host "FAIL compound-assignment compatibility: $($_.Exception.Message)"
    exit 1
}
