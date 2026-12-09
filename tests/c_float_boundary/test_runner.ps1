#!/usr/bin/env pwsh
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false, $true)
. "$PSScriptRoot/run_boundary.ps1"

function Assert-Equal($Actual, $Expected) {
    if ($Actual -cne $Expected) { throw "expected '$Expected', got '$Actual'" }
}
function Assert-Rejected([scriptblock]$Action) {
    $rejected = $false
    try { & $Action } catch { $rejected = $true }
    if (-not $rejected) { throw 'expected rejection' }
}

$checks = 0
try {
    $gnuLanes = @(Get-BoundaryLanes @('gcc', 'clang') @('c99', 'c11', 'c17', 'c23') @('O0', 'O2'))
    $msvcLanes = @(Get-BoundaryLanes @('msvc') @('c11') @('O0', 'O2'))
    $lanes = @($gnuLanes) + @($msvcLanes)
    Assert-Equal $lanes.Count 18
    Assert-Equal @($lanes.Name | Select-Object -Unique).Count 18
    ++$checks
    Assert-Equal ((Get-ConfigurationValues @('gcc,clang') Compiler @('gcc', 'clang')) -join ',') 'gcc,clang'
    Assert-Rejected { Get-ConfigurationValues @('gcc,gcc') Compiler @('gcc', 'clang') }
    Assert-Rejected { Get-ConfigurationValues @('unknown') Compiler @('gcc', 'clang') }
    Assert-Rejected { Get-BoundaryLanes @('msvc') @('c17') @('O0') }
    ++$checks

    # These are process-result fixtures, not executions of the C roundtrip case.
    $pass = 'PASS roundtrip values=11 routes=4 calls=44'
    foreach ($ending in @('', "`n", "`r`n")) {
        Assert-RoundtripResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 0; StdoutText = $pass + $ending })
        Assert-RoundtripResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 0; StdoutText = "layout Sample size=24 narrow=0 wide=8 tag=16`n$pass$ending" })
    }
    ++$checks
    foreach ($output in @('', 'PASS roundtrip values=10 routes=4 calls=44', "prefix $pass", "$pass`nextra", "$pass`n$pass", $pass.ToLowerInvariant())) {
        Assert-Rejected { Assert-RoundtripResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 0; StdoutText = $output }) }
    }
    ++$checks
    foreach ($state in @(
        @{ Started = $false; TimedOut = $false; ExitCode = 0 },
        @{ Started = $true; TimedOut = $true; ExitCode = 0 },
        @{ Started = $true; TimedOut = $false; ExitCode = 1 }
    )) {
        $state.StdoutText = $pass
        Assert-Rejected { Assert-RoundtripResult ([pscustomobject]$state) }
    }
    ++$checks

    $diagnostic = 'Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format'
    foreach ($stream in @('StdoutText', 'StderrText')) {
        $result = @{ Started = $true; TimedOut = $false; ExitCode = 2; StartError = $null; StdoutText = ''; StderrText = '' }
        $result[$stream] = "compiler: #error `"$diagnostic`""
        Assert-FormatCompilationResult ([pscustomobject]$result) 'f32'
    }
    ++$checks
    foreach ($change in @(
        @{ ExitCode = 0 }, @{ Started = $false }, @{ TimedOut = $true },
        @{ StartError = 'capture failed' }, @{ StderrText = 'unrelated compiler error' },
        @{ StderrText = $diagnostic.Replace('f32', 'f64') },
        @{ StderrText = $diagnostic.Replace('docs/LANGUAGE_SPEC.md#c-float-format', 'wrong-doc') }
    )) {
        $result = @{ Started = $true; TimedOut = $false; ExitCode = 1; StartError = $null; StdoutText = ''; StderrText = $diagnostic }
        foreach ($key in $change.Keys) { $result[$key] = $change[$key] }
        Assert-Rejected { Assert-FormatCompilationResult ([pscustomobject]$result) 'f32' }
    }
    Assert-FormatCompilationResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 0; StartError = $null; StdoutText = ''; StderrText = '' }) ''
    Assert-Rejected { Assert-FormatCompilationResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 1; StartError = $null; StdoutText = ''; StderrText = $diagnostic }) '' }
    ++$checks
    $wideDiagnostic = 'Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format'
    Assert-FormatCompilationResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 2; StartError = $null; StdoutText = $wideDiagnostic; StderrText = '' }) 'f64'
    Assert-Rejected { Assert-FormatCompilationResult ([pscustomobject]@{ Started = $true; TimedOut = $false; ExitCode = 2; StartError = $null; StdoutText = $diagnostic; StderrText = '' }) 'f64' }
    ++$checks

    $visits = [Collections.Generic.List[string]]::new()
    $all = Invoke-BoundaryObservations $lanes {
        param($lane, $profile)
        $visits.Add("$($lane.Name)/$profile")
    }
    Assert-Equal $visits.Count 36
    Assert-Equal @($visits | Select-Object -Unique).Count 36
    Assert-Equal (Format-BoundarySummary $all) '合計: 36  PASS: 36  FAIL: 0  SKIP: 0'
    ++$checks
    $mixed = Invoke-BoundaryObservations $lanes {
        param($lane, $profile)
        if ($lane.Compiler -ceq 'gcc' -and $lane.Std -ceq 'c99' -and $lane.Opt -ceq 'O0' -and $profile -ceq 'hosted') { throw 'fixture stage failure' }
    }
    Assert-Equal (Format-BoundarySummary $mixed) '合計: 36  PASS: 35  FAIL: 1  SKIP: 0'
    ++$checks
    $failed = Invoke-BoundaryObservations $msvcLanes { throw 'fixture unavailable compiler' }
    Assert-Equal (Format-BoundarySummary $failed) '合計: 4  PASS: 0  FAIL: 4  SKIP: 0'
    ++$checks
    $formatVisits = [Collections.Generic.List[string]]::new()
    $expanded = Invoke-BoundaryObservations $lanes {
        param($lane, $profile, $observation)
        $formatVisits.Add("$($lane.Name)/$profile/$observation")
    } (@('roundtrip') + @((Get-FormatScenarios).Name))
    Assert-Equal $formatVisits.Count 288
    Assert-Equal @($formatVisits | Select-Object -Unique).Count 288
    Assert-Equal (Format-BoundarySummary $expanded) '合計: 288  PASS: 288  FAIL: 0  SKIP: 0'
    ++$checks
    Write-Output "合計: $checks  PASS: $checks  FAIL: 0  SKIP: 0"
    exit 0
} catch {
    Write-Host "FAIL self-test $($_.Exception.Message)"
    Write-Output "合計: $($checks + 1)  PASS: $checks  FAIL: 1  SKIP: 0"
    exit 1
}
