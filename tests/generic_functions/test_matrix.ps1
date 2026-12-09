#!/usr/bin/env pwsh
#requires -Version 7.0
param([string]$RecordDirectory = '')

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory) } else {
    Join-Path $root "target/test-logs/generic-functions/contracts-$([guid]::NewGuid().ToString('N'))"
}
. "$PSScriptRoot/run_matrix.ps1" -LibraryOnly
$TuRoot = $root
Import-Module "$TuRoot/tests/test_support/CapturedCommand.psm1" -Force
$shell = (Get-Process -Id $PID).Path
$runner = @('-NoProfile', '-File', "$PSScriptRoot/run_matrix.ps1", '-Compiler', 'gcc', '-Standard', 'c11', '-Optimization', 'O0')

function Require($Condition, [string]$Reason) {
    if (-not $Condition) { throw $Reason }
}

function Reject([scriptblock]$Action, [string]$Reason) {
    $actual = ''
    try { & $Action } catch { $actual = $_.Exception.Message }
    Require ($actual -like $Reason) "Expected $Reason, got '$actual'"
}

$all = @(Get-TaggedLanes)
Require ($all.Count -eq 32 -and @($all.Name | Select-Object -Unique).Count -eq 32) 'Expected 32 distinct lanes'
$unqualified = Invoke-TaggedCommand 'unqualified' $shell ($runner + @('-RecordDirectory', "$logs/unqualified")) $logs
$failed = Get-Content "$logs/unqualified/summary.json" -Raw | ConvertFrom-Json
Require ($unqualified.ExitCode -eq 1 -and -not $failed.complete -and $failed.error -like '*subset requires -Probe*') 'Unqualified subset was accepted'

$probe = Invoke-TaggedCommand 'probe' $shell ($runner + @('-Probe', '-RecordDirectory', "$logs/probe")) $logs 600000
Assert-TaggedCompleted $probe
$summary = Get-Content "$logs/probe/summary.json" -Raw | ConvertFrom-Json
Require ($summary.failed -eq 0 -and -not $summary.complete -and $summary.probe) 'A probe cannot qualify the full matrix'
$lanes = @(Get-TaggedLanes gcc c11 O0)
$cases = @(Read-TaggedOracle "$PSScriptRoot/cases.csv" $GenericFunctionCaseCount)
Assert-TaggedCoverage $summary.records $lanes $cases -RequireLogs
$rejections = Get-Content "$logs/probe/rejections/results.json" -Raw | ConvertFrom-Json
Require ($rejections.Count -eq 6 -and @($rejections.name | Where-Object { $_ -like 'hosted-*' }).Count -eq 3 -and
    @($rejections.name | Where-Object { $_ -like 'freestanding-*' }).Count -eq 3) 'Missing rejection checks'

Reject { Assert-TaggedCoverage @($summary.records[0]) $lanes $cases } '*missing matrix lane*'
$ordered = $cases | Where-Object id -CEQ 'call_and_array_order'
$observed = $summary.records[0].cases | Where-Object id -CEQ $ordered.id
$ordered.trace = '2;1;3;4'
Require ((Get-TaggedResultFailure $observed.result $ordered hosted) -eq 'stdout') 'An inverted evaluation order was accepted'
$observed.result.TimedOut = $true
Require ((Get-TaggedResultFailure $observed.result $ordered hosted) -eq 'timeout') 'A timeout was accepted'
$observed.result.Started = $false
Require ((Get-TaggedResultFailure $observed.result $ordered hosted) -eq 'start') 'A startup failure was accepted'

Write-Host "PASS generic-functions runner contracts; logs=$logs"
