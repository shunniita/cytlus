#!/usr/bin/env pwsh
[CmdletBinding()]
param(
    [string[]]$Compiler = @('gcc'),
    [string[]]$Std = @('c11'),
    [string[]]$Opt = @('O0'),
    [string]$LogDirectory = ''
)

function Get-ConfigurationValues($Values, [string]$Name, [string[]]$Allowed) {
    $selected = @($Values | ForEach-Object { $_.Split(',').Trim() })
    if ($selected.Count -eq 0) { throw "-$Name requires a value" }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($value in $selected) {
        if ($value -cnotin $Allowed -or -not $seen.Add($value)) {
            throw "invalid or duplicate -${Name} value '$value'"
        }
    }
    $selected
}

function Get-BoundaryLanes($Compilers, $Standards, $Optimizations) {
    foreach ($cc in $Compilers) {
        if ($cc -ceq 'msvc' -and ($Standards.Count -ne 1 -or $Standards[0] -cne 'c11')) {
            throw 'msvc requires -Std c11'
        }
        foreach ($standard in $Standards) {
            foreach ($optimization in $Optimizations) {
                [pscustomobject]@{ Compiler = $cc; Std = $standard; Opt = $optimization
                    Name = "$cc-$standard-$optimization" }
            }
        }
    }
}

function Assert-RoundtripResult($Result) {
    if (-not $Result.Started -or $Result.TimedOut -or $Result.ExitCode -ne 0) {
        throw 'roundtrip process failed'
    }
    $lines = @($Result.StdoutText.TrimEnd("`r", "`n") -split '\r?\n')
    $pass = 'PASS roundtrip values=11 routes=4 calls=44'
    if ($lines[-1] -cne $pass -or @($lines | Where-Object { $_ -ceq $pass }).Count -ne 1) {
        throw 'program missing exact roundtrip total'
    }
}

function Assert-FormatCompilationResult($Result, [string]$RejectedWidth) {
    if (-not $Result.Started -or $Result.TimedOut -or $Result.StartError) {
        throw 'format compilation process or capture failed'
    }
    if (-not $RejectedWidth) {
        if ($Result.ExitCode -ne 0) { throw 'uncorrupted width compilation failed' }
        return
    }
    $cType, $format = if ($RejectedWidth -ceq 'f32') { 'float', 'binary32' } else { 'double', 'binary64' }
    $expected = "Cytlus $RejectedWidth requires C $cType to be IEEE 754 $format; see docs/LANGUAGE_SPEC.md#c-float-format"
    $output = $Result.StdoutText + "`n" + $Result.StderrText
    if ($Result.ExitCode -eq 0 -or -not $output.Contains($expected)) {
        throw "missing nonzero compilation with diagnostic: $expected"
    }
}

function Get-FormatScenarios {
    @(
        @{ Name = 'f32-bad-f32'; Case = 'f32'; Corrupt = 'F32'; Reject = 'f32' },
        @{ Name = 'f64-bad-f64'; Case = 'f64'; Corrupt = 'F64'; Reject = 'f64' },
        @{ Name = 'f32-bad-f64'; Case = 'f32'; Corrupt = 'F64'; Reject = '' },
        @{ Name = 'f64-bad-f32'; Case = 'f64'; Corrupt = 'F32'; Reject = '' },
        @{ Name = 'both-bad-both'; Case = 'roundtrip'; Corrupt = 'BOTH'; Reject = 'f32' },
        @{ Name = 'f64-bad-both'; Case = 'f64'; Corrupt = 'BOTH'; Reject = 'f64' },
        @{ Name = 'none-bad-both'; Case = 'none'; Corrupt = 'BOTH'; Reject = '' }
    )
}

function Invoke-BoundaryObservations($Lanes, [scriptblock]$RunProfile, [string[]]$Observations = @('roundtrip')) {
    $passed = 0
    $failed = 0
    foreach ($lane in $Lanes) {
        foreach ($profile in @('hosted', 'freestanding')) {
            foreach ($observation in $Observations) {
                try {
                    & $RunProfile $lane $profile $observation
                    ++$passed
                    Write-Host "PASS $($lane.Name) $profile $observation"
                } catch {
                    ++$failed
                    Write-Host "FAIL $($lane.Name) $profile $observation $($_.Exception.Message)"
                }
            }
        }
    }
    [pscustomobject]@{ Passed = $passed; Failed = $failed }
}

function Format-BoundarySummary($Counts) {
    "合計: $($Counts.Passed + $Counts.Failed)  PASS: $($Counts.Passed)  FAIL: $($Counts.Failed)  SKIP: 0"
}

function Invoke-Stage([string]$Directory, [string]$Name, [string]$Executable, [string[]]$Arguments, [switch]$AllowCompilerFailure) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Directory -TimeoutMilliseconds 120000
    $Commands.Add([pscustomobject]@{ Name = $Name; FilePath = $Executable; Arguments = $Arguments
        ExitCode = $result.ExitCode; Started = $result.Started; TimedOut = $result.TimedOut; StartError = $result.StartError
        StdoutPath = $result.StdoutPath; StderrPath = $result.StderrPath })
    [IO.File]::WriteAllText((Join-Path $Directory "$Name.exit.txt"), "$($result.ExitCode)`n", $Utf8)
    if (-not $result.Started -or $result.TimedOut -or $result.StartError -or ($result.ExitCode -ne 0 -and -not $AllowCompilerFailure)) {
        throw "$Name failed (exit=$($result.ExitCode)); $($result.StderrPath)"
    }
    return $result
}

# Dot-sourcing exposes the same decision and aggregation functions to the self-test.
if ($MyInvocation.InvocationName -eq '.') { return }

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Utf8 = [Text.UTF8Encoding]::new($false, $true)
[Console]::OutputEncoding = $Utf8
$ProjectRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
foreach ($module in 'CapturedCommand', 'CargoArtifact', 'MsvcEnvironment') {
    Import-Module "$ProjectRoot/tests/test_support/$module.psm1" -Force
}
if (-not $LogDirectory) {
    $LogDirectory = Join-Path $ProjectRoot "target/test-logs/c-float-boundary/$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
}
$LogDirectory = [IO.Path]::GetFullPath($LogDirectory)
$null = [IO.Directory]::CreateDirectory($LogDirectory)
$Commands = [Collections.Generic.List[object]]::new()
$counts = [pscustomobject]@{ Passed = 0; Failed = 0 }
try {
    $compilers = @(Get-ConfigurationValues $Compiler 'Compiler' @('gcc', 'clang', 'msvc'))
    $standards = @(Get-ConfigurationValues $Std 'Std' @('c99', 'c11', 'c17', 'c23'))
    $optimizations = @(Get-ConfigurationValues $Opt 'Opt' @('O0', 'O2'))
    $lanes = @(Get-BoundaryLanes $compilers $standards $optimizations)
    Write-Host "logs: $LogDirectory"
    $build = Invoke-Stage $LogDirectory 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
    $cytlus = Get-CytlusCargoExecutable $build.StdoutText
    $msvc = if ('msvc' -cin $compilers) { Initialize-MsvcEnvironment }
    $scenarios = @(Get-FormatScenarios)
    $counts = Invoke-BoundaryObservations $lanes {
        param($lane, $profile, $observation)
        $directory = Join-Path $LogDirectory "$($lane.Name)-$profile-$observation"
        $null = [IO.Directory]::CreateDirectory($directory)
        $scenario = if ($observation -cne 'roundtrip') { $scenarios | Where-Object Name -CEQ $observation }
        $case = if ($scenario) { $scenario.Case } else { 'roundtrip' }
        $source = Join-Path $PSScriptRoot "cases/$case.cyt"
        $arguments = if ($profile -eq 'freestanding') { @('--freestanding', $source) } else { @($source) }
        $conversion = Invoke-Stage $directory 'transpile' $cytlus $arguments
        $generated = Join-Path $directory 'generated.c'
        [IO.File]::WriteAllText($generated, $conversion.StdoutText, $Utf8)
        if ($scenario) {
            $header = Join-Path $PSScriptRoot 'bad_float_format.h'
            if ($lane.Compiler -ceq 'msvc') {
                if (-not $msvc) { throw 'MSVC x64 compiler unavailable' }
                $flags = Get-MsvcC11Arguments -Opt $lane.Opt -Source $generated -Executable (Join-Path $directory 'generated.exe')
                $result = Invoke-Stage $directory 'compile-format' $msvc ($flags + @('/c', "/FI$header", "/DCYTLUS_BAD_$($scenario.Corrupt)")) -AllowCompilerFailure
            } else {
                $flags = @("-std=$($lane.Std)", "-$($lane.Opt)", '-pedantic-errors', '-Wall', '-Wextra')
                $result = Invoke-Stage $directory 'compile-format' $lane.Compiler ($flags + @('-include', $header, "-DCYTLUS_BAD_$($scenario.Corrupt)", '-c', $generated, '-o', (Join-Path $directory 'generated.obj'))) -AllowCompilerFailure
            }
            Assert-FormatCompilationResult $result $scenario.Reject
            return
        }
        $generatedObject = Join-Path $directory 'generated.obj'
        $vendorObject = Join-Path $directory 'vendor.obj'
        $executable = Join-Path $directory 'roundtrip.exe'
        $vendor = Join-Path $PSScriptRoot 'vendor.c'
        if ($lane.Compiler -ceq 'msvc') {
            if (-not $msvc) { throw 'MSVC x64 compiler unavailable' }
            $generatedFlags = Get-MsvcC11Arguments -Opt $lane.Opt -Source $generated -Executable (Join-Path $directory 'generated.exe')
            $vendorFlags = Get-MsvcC11Arguments -Opt $lane.Opt -Source $vendor -Executable (Join-Path $directory 'vendor.exe')
            $null = Invoke-Stage $directory 'compile-generated' $msvc ($generatedFlags + @('/c'))
            $null = Invoke-Stage $directory 'compile-vendor' $msvc ($vendorFlags + @('/c'))
            $null = Invoke-Stage $directory 'link' $msvc @('/nologo', $generatedObject, $vendorObject, "/Fe$executable")
        } else {
            $flags = @("-std=$($lane.Std)", "-$($lane.Opt)", '-pedantic-errors', '-Wall', '-Wextra')
            $null = Invoke-Stage $directory 'compile-generated' $lane.Compiler ($flags + @('-c', $generated, '-o', $generatedObject))
            $null = Invoke-Stage $directory 'compile-vendor' $lane.Compiler ($flags + @('-c', $vendor, '-o', $vendorObject))
            $null = Invoke-Stage $directory 'link' $lane.Compiler @($generatedObject, $vendorObject, '-o', $executable)
        }
        $program = Invoke-Stage $directory 'program' $executable @()
        Assert-RoundtripResult $program
    } (@('roundtrip') + @($scenarios.Name))
} catch {
    ++$counts.Failed
    Write-Host "FAIL setup $($_.Exception.Message)"
} finally {
    [IO.File]::WriteAllText((Join-Path $LogDirectory 'commands.json'), (ConvertTo-Json -InputObject @($Commands.ToArray()) -Depth 6), $Utf8)
}
Write-Output (Format-BoundarySummary $counts)
if ($counts.Failed -gt 0) { exit 1 }
exit 0
