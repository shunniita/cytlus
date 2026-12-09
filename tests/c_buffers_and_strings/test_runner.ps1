#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'run_boundary.ps1')

function Assert-CbsRejected([scriptblock]$Check, [string]$Message) {
    try { & $Check } catch {
        if ($_.Exception.Message -cnotlike $Message) { throw }
        return
    }
    throw "expected rejection: $Message"
}

function New-CbsResult([int]$ExitCode, [string]$StdoutText, [string]$StderrText = '', [bool]$TimedOut = $false) {
    @{ ExitCode = $ExitCode; StdoutText = $StdoutText; StderrText = $StderrText
        TimedOut = $TimedOut; Started = $true; StartError = '' }
}

$default = @{ trap = $false; trace = @() }
$trap = @{ trap = $true; trace = @('arg 1') }
Assert-CbsOutcome (New-CbsResult 0 "CBS_OK`r`n") $default 'hosted'
Assert-CbsOutcome (New-CbsResult 42 "arg 1`nCYTLUS_TRAP_HANDLER`n") $trap 'freestanding'
Assert-CbsOutcome (New-CbsResult 3 "arg 1`n") $trap 'hosted' $true
Assert-CbsOutcome (New-CbsResult 134 "arg 1`n") $trap 'hosted' $false
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 42 "CYTLUS_TRAP_HANDLER`n") $trap 'freestanding' } '*expected trace'
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 42 "arg 1`narg 2`nCYTLUS_TRAP_HANDLER`n") $trap 'freestanding' } '*expected trace'
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 42 "arg 1`ncalled text`nCYTLUS_TRAP_HANDLER`n") $trap 'freestanding' } '*expected trace'
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 42 "arg 1`n") $trap 'freestanding' } '*expected trace'
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 139 "arg 1`n") $trap 'hosted' $false } '*expected 134'
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 0 "CBS_OK`n" 'wrong') $default 'freestanding' } '*stderr'
Assert-CbsRejected { Assert-CbsOutcome (New-CbsResult 0 "CBS_OK`n" '' $true) $default 'hosted' } '*did not complete'

Assert-CbsFreestanding 'const char *text = "strlen(unsafe)"; /* memcpy(a,b,n) */'
Assert-CbsRejected { Assert-CbsFreestanding 'v = strlen(text);' } '*hosted C library*'
Assert-CbsRejected { Assert-CbsFreestanding '#include <stdio.h>' } '*hosted C library*'
Assert-CbsOccurrences 'next(); next();' @{ 'next(' = 2 }
Assert-CbsRejected { Assert-CbsOccurrences 'next(); next();' @{ 'next(' = 1 } } '*2 times*expected 1'
Assert-CbsRejected { Assert-CbsSuccess (New-CbsResult 0 'unit.c' 'warn') 'compile' -Quiet } '*diagnostics'
Assert-CbsRejected { Assert-CbsSuccess (New-CbsResult 0 'warning C4000: sample') 'compile' -Msvc } '*diagnostics'
Assert-CbsRejected { Get-CbsValues @('gcc,gcc') 'Compiler' @('gcc') } '*duplicate*'
Assert-CbsRejected { Get-CbsLanes @('msvc') @('c23') @('O0') } 'msvc requires*'

$lanes = @(Get-CbsLanes @('gcc', 'clang') @('c99', 'c11', 'c17', 'c23') @('O0', 'O2'))
if ($lanes.Count -ne 16 -or @($lanes.Name | Select-Object -Unique).Count -ne 16) {
    throw 'expected 16 distinct GCC and Clang lanes'
}
$sample = @($lanes[0]) + @(Get-CbsLanes @('msvc') @('c11') @('O0'))
$sample[1].SkipReason = 'MSVC unavailable in self-test'
$cases = @(
    [pscustomobject]@{ BaseName = 'good' },
    [pscustomobject]@{ BaseName = 'bad' }
)
$counts = Invoke-CbsMatrix $sample $cases {
    param($lane, $profile, $case)
    if ($case.BaseName -ceq 'bad') { throw 'expected test failure' }
}
if ($counts.Passed -ne 2 -or $counts.Failed -ne 2 -or $counts.Skipped -ne 4) {
    throw 'unexpected aggregation result'
}
Write-Output 'PASS C buffers and strings runner contracts'
