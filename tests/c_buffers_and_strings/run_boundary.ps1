#!/usr/bin/env pwsh
[CmdletBinding()]
param(
    [string[]]$Compiler = @('gcc'),
    [string[]]$Std = @('c11'),
    [string[]]$Opt = @('O0'),
    [string]$LogDirectory = ''
)

function Get-CbsValues([string[]]$Values, [string]$Name, [string[]]$Allowed) {
    $selected = @($Values | ForEach-Object { $_.Split(',').Trim() })
    if ($selected.Count -eq 0) { throw "-$Name requires a value" }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($value in $selected) {
        if ($value -cnotin $Allowed -or -not $seen.Add($value)) {
            throw "invalid or duplicate -$Name value '$value'"
        }
    }
    $selected
}

function Get-CbsLanes([string[]]$Compilers, [string[]]$Standards, [string[]]$Optimizations) {
    foreach ($cc in $Compilers) {
        if ($cc -ceq 'msvc' -and ($Standards.Count -ne 1 -or $Standards[0] -cne 'c11')) {
            throw 'msvc requires -Std c11'
        }
        foreach ($standard in $Standards) {
            foreach ($optimization in $Optimizations) {
                [pscustomobject]@{
                    Compiler = $cc; Std = $standard; Opt = $optimization; Name = "$cc-$standard-$optimization"
                    Executable = ''; SkipReason = ''
                }
            }
        }
    }
}

function Invoke-CbsStage(
    [string]$Directory, [string]$Name, [string]$Executable, [string[]]$Arguments,
    [int]$TimeoutMilliseconds = 120000
) {
    $null = [IO.Directory]::CreateDirectory($Directory)
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments -WorkingDirectory $ProjectRoot -LogDirectory $Directory -TimeoutMilliseconds $TimeoutMilliseconds
    $record = [ordered]@{
        Executable = $Executable; Arguments = $Arguments; WorkingDirectory = $ProjectRoot
        ExitCode = $result.ExitCode; Started = $result.Started; TimedOut = $result.TimedOut
        StartError = $result.StartError; StdoutPath = $result.StdoutPath; StderrPath = $result.StderrPath
    }
    [IO.File]::WriteAllText((Join-Path $Directory "$Name.command.json"), ($record | ConvertTo-Json -Depth 5), $Utf8)
    if (-not $result.Started -or $result.TimedOut -or $result.StartError -or $null -eq $result.ExitCode) {
        throw "$Name did not complete; see $Directory"
    }
    $result
}

function Assert-CbsSuccess($Result, [string]$Stage, [switch]$Quiet, [switch]$Msvc) {
    if ($Result.ExitCode -ne 0) { throw "$Stage exited $($Result.ExitCode)" }
    if (($Quiet -and $Result.StderrText.Length -gt 0) -or
        ($Msvc -and ($Result.StdoutText + $Result.StderrText) -match '\bwarning C[0-9]+\b')) {
        throw "$Stage produced diagnostics"
    }
}

function Assert-CbsFreestanding([string]$Generated) {
    $tokens = [regex]::Replace($Generated, '//[^\r\n]*|/\*[\s\S]*?\*/|"(?:[^"\\]|\\.)*"|''(?:[^''\\]|\\.)*''', ' ')
    if ($tokens -match '(?m)^\s*#\s*include\s*<(?:stdlib|stdio|string)\.h>' -or
        $tokens -cmatch '\b(?:abort|exit|_Exit|strlen|memcmp|memchr|memcpy|memmove|memset|printf|puts|malloc|free)\s*\(') {
        throw 'freestanding output uses a hosted C library facility'
    }
}

function Assert-CbsOutcome($Result, $Expected, [string]$Profile, [bool]$IsWindowsPlatform = $IsWindows) {
    if (-not $Result.Started -or $Result.TimedOut -or $Result.StartError -or $null -eq $Result.ExitCode) {
        throw 'program did not complete'
    }
    $expectedLines = @($Expected.trace)
    $exitCode = 0
    if (-not $Expected.trap) {
        $expectedLines += 'CBS_OK'
    } elseif ($Profile -ceq 'freestanding') {
        $expectedLines += 'CYTLUS_TRAP_HANDLER'
        $exitCode = 42
    } else {
        $exitCode = if ($IsWindowsPlatform) { 3 } else { 134 }
    }
    $expectedOutput = if ($expectedLines.Count -gt 0) { ($expectedLines -join "`n") + "`n" } else { '' }
    if ($Result.ExitCode -ne $exitCode) { throw "program exited $($Result.ExitCode), expected $exitCode" }
    if ($Result.StderrText.Length -gt 0) { throw 'program produced stderr' }
    if ($Result.StdoutText.Replace("`r`n", "`n") -cne $expectedOutput) {
        throw 'program output differs from the expected trace'
    }
}

function Assert-CbsOccurrences([string]$Generated, $Occurrences) {
    foreach ($fragment in $Occurrences.Keys) {
        $actual = [regex]::Matches($Generated, [regex]::Escape($fragment)).Count
        if ($actual -ne $Occurrences[$fragment]) {
            throw "generated C contains '$fragment' $actual times; expected $($Occurrences[$fragment])"
        }
    }
}

function Invoke-CbsTranslationUnit($Lane, [string]$Directory, [string]$Stage, [string]$Source,
    [string]$Object, [string]$Header = '', [switch]$Freestanding) {
    if ($Lane.Compiler -ceq 'msvc') {
        $flags = Get-MsvcC11Arguments -Opt $Lane.Opt -Source $Source -Executable ([IO.Path]::ChangeExtension($Object, '.exe'))
        if ($Header) { $flags += "/FI$Header" }
        $result = Invoke-CbsStage $Directory $Stage $Lane.Executable ($flags + @('/c'))
        Assert-CbsSuccess $result $Stage -Msvc
        return
    }
    $flags = @("-std=$($Lane.Std)", "-$($Lane.Opt)", '-pedantic-errors', '-Werror=implicit-function-declaration',
        '-Werror=unused-function', '-Werror=parentheses', '-Werror=unused-label')
    if ($Header) { $flags += @('-include', $Header) }
    if ($Freestanding) { $flags += @('-ffreestanding', '-fno-builtin') }
    if ($Lane.Std -ceq 'c23') {
        $flags += @('-include', (Join-Path $ProjectRoot 'tests/e2e/c23_reserved_name_probe.h'))
    }
    $result = Invoke-CbsStage $Directory $Stage $Lane.Executable ($flags + @('-c', $Source, '-o', $Object))
    Assert-CbsSuccess $result $Stage -Quiet
}

function Invoke-CbsObservation($Lane, [string]$Profile, [IO.FileInfo]$Case, [string]$Directory, $Expected) {
    $arguments = if ($Profile -ceq 'freestanding') { @('--freestanding', $Case.FullName) } else { @($Case.FullName) }
    $conversion = Invoke-CbsStage $Directory 'transpile' $Cytlus $arguments
    Assert-CbsSuccess $conversion 'transpile' -Quiet
    $generated = Join-Path $Directory 'generated.c'
    [IO.File]::WriteAllText($generated, $conversion.StdoutText, $Utf8)
    Assert-CbsOccurrences $conversion.StdoutText $Expected.occurrences
    if ($Profile -ceq 'freestanding') {
        Assert-CbsFreestanding $conversion.StdoutText
    }
    $msvc = $Lane.Compiler -ceq 'msvc'
    $objectExtension = if ($msvc) { 'obj' } else { 'o' }
    $generatedObject = Join-Path $Directory "generated.$objectExtension"
    $vendorObject = Join-Path $Directory "vendor.$objectExtension"
    $executable = Join-Path $Directory 'case.exe'
    $vendor = Join-Path $PSScriptRoot 'vendor.c'
    $header = Join-Path $PSScriptRoot 'declarations.h'
    Invoke-CbsTranslationUnit $Lane $Directory 'compile-generated' $generated $generatedObject $header -Freestanding:($Profile -ceq 'freestanding')
    Invoke-CbsTranslationUnit $Lane $Directory 'compile-vendor' $vendor $vendorObject
    $link = if ($msvc) { @('/nologo', $generatedObject, $vendorObject, "/Fe$executable") } else {
        @($generatedObject, $vendorObject, '-o', $executable)
    }
    $result = Invoke-CbsStage $Directory 'link' $Lane.Executable $link
    Assert-CbsSuccess $result 'link' -Quiet:(!$msvc) -Msvc:$msvc
    $result = Invoke-CbsStage $Directory 'program' $executable @() 10000
    Assert-CbsOutcome $result $Expected $Profile
}

function Invoke-CbsMatrix($Lanes, $Cases, [scriptblock]$Run) {
    $counts = [pscustomobject]@{ Passed = 0; Failed = 0; Skipped = 0 }
    foreach ($lane in $Lanes) {
        if ($lane.SkipReason) {
            $skipped = 2 * $Cases.Count
            Write-Host "SKIP $($lane.Name) $skipped observations: $($lane.SkipReason)"
            $counts.Skipped += $skipped
            continue
        }
        foreach ($profile in 'hosted', 'freestanding') {
            foreach ($case in $Cases) {
                $label = "$($lane.Name) $profile $($case.BaseName)"
                try {
                    & $Run $lane $profile $case
                    Write-Host "PASS $label"
                    $counts.Passed += 1
                } catch {
                    Write-Host "FAIL $label $($_.Exception.Message)"
                    $counts.Failed += 1
                }
            }
        }
    }
    $counts
}

function Initialize-CbsTools($Lanes) {
    $probe = Join-Path $ProjectRoot 'tests/test_support/compiler_family.c.in'
    foreach ($cc in ($Lanes.Compiler | Select-Object -Unique)) {
        $probeArgs = @('-E', '-P', '-x', 'c', $probe)
        $executable = if ($cc -ceq 'msvc') { Initialize-MsvcEnvironment } else {
            (Get-Command $cc -CommandType Application | Select-Object -First 1).Source
        }
        $configured = @($Lanes | Where-Object Compiler -CEQ $cc)
        if (-not $executable) {
            foreach ($lane in $configured) { $lane.SkipReason = 'MSVC x64 build tools were not found' }
            continue
        }
        if ($cc -ceq 'msvc') { $probeArgs = @('/nologo', '/EP', '/Tc', $probe) }
        $family = Invoke-CbsStage $LogDirectory "$cc-family" $executable $probeArgs
        Assert-CbsSuccess $family "$cc-family" -Quiet:($cc -cne 'msvc')
        if ($family.StdoutText.Trim() -cne $cc) { throw "expected $cc compiler, got $($family.StdoutText.Trim())" }
        foreach ($lane in $configured) { $lane.Executable = $executable }
    }
}

if ($MyInvocation.InvocationName -eq '.') { return }

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Utf8 = [Text.UTF8Encoding]::new($false, $true)
[Console]::OutputEncoding = $Utf8
$ProjectRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
foreach ($module in 'CapturedCommand', 'CargoArtifact', 'MsvcEnvironment') {
    Import-Module (Join-Path $ProjectRoot "tests/test_support/$module.psm1") -Force
}
if (-not $LogDirectory) {
    $LogDirectory = Join-Path $ProjectRoot "target/test-logs/c-buffers-and-strings/$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
}
$LogDirectory = [IO.Path]::GetFullPath($LogDirectory)
Write-Host "logs: $LogDirectory"
$counts = [pscustomobject]@{ Passed = 0; Failed = 0; Skipped = 0 }
try {
    $compilers = @(Get-CbsValues $Compiler 'Compiler' @('gcc', 'clang', 'msvc'))
    $standards = @(Get-CbsValues $Std 'Std' @('c99', 'c11', 'c17', 'c23'))
    $optimizations = @(Get-CbsValues $Opt 'Opt' @('O0', 'O2'))
    $lanes = @(Get-CbsLanes $compilers $standards $optimizations)
    Initialize-CbsTools $lanes
    $expectations = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'cases.json') -Raw | ConvertFrom-Json -AsHashtable
    $cases = @(foreach ($name in $expectations.Keys) {
        Get-Item -LiteralPath (Join-Path $PSScriptRoot "cases/$name.cyt")
    })
    if ($cases.Count -eq 0) { throw 'no C buffer cases' }
    if ($lanes | Where-Object { -not $_.SkipReason }) {
        $build = Invoke-CbsStage $LogDirectory 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
        Assert-CbsSuccess $build 'cargo-build'
        $Cytlus = Get-CytlusCargoExecutable $build.StdoutText
    }
    $counts = Invoke-CbsMatrix $lanes $cases {
        param($lane, $profile, $case)
        $directory = Join-Path $LogDirectory "$($lane.Name)/$profile/$($case.BaseName)"
        Invoke-CbsObservation $lane $profile $case $directory $expectations[$case.BaseName]
    }
} catch {
    Write-Host "FAIL setup $($_.Exception.Message)"
    $counts.Failed += 1
}
Write-Output "合計: $($counts.Passed + $counts.Failed + $counts.Skipped)  PASS: $($counts.Passed)  FAIL: $($counts.Failed)  SKIP: $($counts.Skipped)"
if ($counts.Failed -gt 0) { exit 1 }
exit 0
