#!/usr/bin/env pwsh
#requires -Version 7.0
param(
    [string]$StartCheckout,
    [string]$StartTarget,
    [string]$Python = 'python',
    [string]$LogDirectory
)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$startCommit = '1d2ed3b00c85f772806dc24e3e63954eeec40bfb'
if (-not $LogDirectory) {
    $LogDirectory = Join-Path $root "target/test-logs/checked-shifts/b-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
}
$run = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($LogDirectory)
New-Item -ItemType Directory -Path $run | Out-Null
Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CapturedCommand.psm1"))
Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CargoArtifact.psm1"))

function Get-Tool([string]$Name) {
    (Get-Command $Name -CommandType Application | Select-Object -First 1).Source
}

function Invoke-Logged([string]$Name, [string]$Program, [string[]]$Arguments, [string]$Directory = $root) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Program -ArgumentList $Arguments `
        -WorkingDirectory $Directory -LogDirectory $run
    @{
        executable = $Program
        arguments = $Arguments
        cwd = $Directory
        exit_code = $result.ExitCode
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $run "$Name.json") -Encoding utf8
    if ($result.ExitCode -ne 0) { throw "$Name exited $($result.ExitCode). See $($result.StderrPath)" }
    $result.StdoutText
}

$git = Get-Tool git
if (-not $StartCheckout) {
    $StartCheckout = Join-Path $run 'src'
    $null = Invoke-Logged 'worktree' $git @('worktree', 'add', '--detach', $StartCheckout, $startCommit)
}
$start = (Resolve-Path -LiteralPath $StartCheckout).Path
$head = (Invoke-Logged 'head' $git @('rev-parse', 'HEAD') $start).Trim()
$status = Invoke-Logged 'status' $git @('--no-optional-locks', 'status', '--porcelain=v1', '--untracked-files=all', '--ignored') $start
if ($head -cne $startCommit -or $status) { throw "Expected a clean checkout at $startCommit" }
if (-not $StartTarget) { $StartTarget = Join-Path $run 't' }
$target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($StartTarget)
$relativeTarget = [IO.Path]::GetRelativePath($start, $target)
if (-not [IO.Path]::IsPathRooted($relativeTarget) -and $relativeTarget -notmatch '^\.\.(?:[\\/]|$)') {
    throw 'The build target must be outside the start checkout'
}
if ((Test-Path -LiteralPath $target) -and (Get-ChildItem -LiteralPath $target -Force | Select-Object -First 1)) {
    throw "Expected an empty target directory: $target"
}

$cargo = Get-Tool cargo
$build = Invoke-Logged 'build' $cargo @(
    'build', '--locked', '--bin', 'cytlusc', '--target-dir', $target, '--message-format=json-render-diagnostics'
) $start
$executable = Get-CytlusCargoExecutable $build
if ($build -match '"level":"warning"' -or
    (Select-String -LiteralPath (Join-Path $run 'build.stderr.log') -Pattern '^warning:' -Quiet)) {
    throw 'Cargo emitted a warning. See the build logs.'
}

$null = Invoke-Logged 'rustc' (Get-Tool rustc) @('--version', '--verbose')
$null = Invoke-Logged 'cargo' $cargo @('--version', '--verbose')
$null = Invoke-Logged 'clippy' (Get-Tool clippy-driver) @('--version')
$null = Invoke-Logged 'rustfmt' (Get-Tool rustfmt) @('--version')
$null = Invoke-Logged 'pwsh' (Join-Path $PSHOME 'pwsh.exe') @('--version')
$null = Invoke-Logged 'python' (Get-Tool $Python) @('--version')
$null = Invoke-Logged 'cccc' (Get-Tool cccc) @('--version')

@'
#include <stdint.h>
#if defined(EXPECT_GCC) && (!defined(__GNUC__) || defined(__clang__))
#error Expected GCC
#elif defined(EXPECT_CLANG) && !defined(__clang__)
#error Expected Clang
#endif
#if defined(EXPECT_C23)
#if !defined(__STDC_VERSION__) || __STDC_VERSION__ <= 201710L
#error Unexpected C standard
#endif
#elif __STDC_VERSION__ != EXPECT_STANDARD
#error Unexpected C standard
#endif
extern int32_t probe(int32_t);
int probe(int n) { return n; }
int main(void) { return probe(0); }
'@ | Set-Content -LiteralPath (Join-Path $run 'probe.c') -Encoding ascii
$standards = [ordered]@{
    c99 = '-DEXPECT_STANDARD=199901L'
    c11 = '-DEXPECT_STANDARD=201112L'
    c17 = '-DEXPECT_STANDARD=201710L'
    c23 = '-DEXPECT_C23'
}
foreach ($family in @('gcc', 'clang')) {
    $cc = Get-Tool $family
    $null = Invoke-Logged $family $cc @('--version')
    foreach ($standard in $standards.Keys) {
        $lane = "$family-$standard"
        $null = Invoke-Logged $lane $cc @(
            "-std=$standard", '-Wall', '-Wextra', '-Werror', '-pedantic-errors',
            "-DEXPECT_$($family.ToUpperInvariant())", $standards[$standard],
            'probe.c', '-o', "$lane.exe"
        ) $run
        $null = Invoke-Logged "$lane-run" (Join-Path $run "$lane.exe") @() $run
    }
}

$recordPath = Join-Path $run 'compiler-builds.json'
@{
    start = @{
        commit = $head
        executable = $executable
        sha256 = (Get-FileHash -LiteralPath $executable -Algorithm SHA256).Hash.ToLowerInvariant()
    }
} | ConvertTo-Json | Set-Content -LiteralPath $recordPath -Encoding utf8
Write-Output $recordPath
