#!/usr/bin/env pwsh
param(
    [string[]]$Compiler = @('gcc'),
    [string[]]$Std = @('c11'),
    [string[]]$Opt = @('O0'),
    [string[]]$Profile = @('hosted', 'freestanding'),
    [string]$LogDirectory
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Utf8 = [Text.UTF8Encoding]::new($false, $true)
[Console]::OutputEncoding = $Utf8
Import-Module "$PSScriptRoot/RuntimeSupport.psm1" -Force
Import-Module "$PSScriptRoot/../test_support/CargoArtifact.psm1" -Force
Import-Module "$PSScriptRoot/../test_support/MsvcEnvironment.psm1" -Force
if (-not $LogDirectory) {
    $LogDirectory = Join-Path $Root "target/test-logs/c-callbacks/runtime/$([DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss-fffffff'))"
}
$LogDirectory = [IO.Path]::GetFullPath($LogDirectory)
$null = [IO.Directory]::CreateDirectory($LogDirectory)
$Observations = [Collections.Generic.List[object]]::new()
$Failures = [Collections.Generic.List[string]]::new()

function Invoke-Compile([string]$Name, [string]$Source, [string]$Directory, [string]$Header = '', [switch]$Freestanding) {
    $object = Join-Path $Directory "$Name.obj"
    if ($Family -ceq 'msvc') {
        $options = Get-MsvcC11Arguments -Opt $Optimization -Source $Source -Executable (Join-Path $Directory "$Name.exe")
        $arguments = @($options | Where-Object { $_ -cnotlike '/Fe*' }) + @('/c')
        if ($Header) { $arguments += "/FI$Header" }
    } else {
        $arguments = @("-std=$Standard", "-$Optimization", '-pedantic-errors',
            '-Werror=implicit-function-declaration', '-Werror=incompatible-pointer-types',
            '-Werror=unused-function', '-Werror=parentheses', '-Werror=unused-label')
        if ($Standard -ceq 'c23') {
            $arguments += @('-include', (Join-Path $Root 'tests/e2e/c23_reserved_name_probe.h'))
        }
        if ($Header) { $arguments += @('-include', $Header) }
        if ($Freestanding) { $arguments += @('-ffreestanding', '-fno-builtin') }
        $arguments += @('-c', $Source, '-o', $object)
    }
    $result = Invoke-CallbackCommand $Name $CCompiler $arguments $Root $Directory
    Assert-CallbackCompileOutcome $result ($Family -ceq 'msvc')
    return $object
}

try {
    $compilers = @(Get-CallbackSelection $Compiler @('gcc', 'clang', 'msvc'))
    $standards = @(Get-CallbackSelection $Std @('c99', 'c11', 'c17', 'c23'))
    $optimizations = @(Get-CallbackSelection $Opt @('O0', 'O2'))
    $profiles = @(Get-CallbackSelection $Profile @('hosted', 'freestanding'))
    if ('msvc' -cin $compilers -and ($standards.Count -ne 1 -or $standards[0] -cne 'c11')) {
        throw 'MSVC requires -Std c11; run other standards separately'
    }
    $cases = @(Get-Content -LiteralPath "$PSScriptRoot/cases.json" -Raw -Encoding utf8 | ConvertFrom-Json)
    if ($cases.Count -eq 0) { throw 'no runtime cases' }
    $caseNames = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($case in $cases) {
        if ($case.Name -cnotmatch '^[a-z][a-z0-9_]*$' -or -not $caseNames.Add($case.Name)) {
            throw "invalid or duplicate case name '$($case.Name)'"
        }
    }
    $inputs = @('Cargo.toml', 'Cargo.lock', 'tests/c_callbacks/cases.json',
        'tests/c_callbacks/run_runtime.ps1', 'tests/c_callbacks/RuntimeSupport.psm1', 'tests/c_callbacks/trap_handler.c')
    if ('c23' -cin $standards) { $inputs += 'tests/e2e/c23_reserved_name_probe.h' }
    foreach ($case in $cases) {
        $inputs += @($case.Source, $case.Header) + @($case.SupportSources)
        if ($case.PSObject.Properties['ExtraInputs']) { $inputs += @($case.ExtraInputs) }
    }
    $hashes = @($inputs | Sort-Object -Unique | ForEach-Object { Get-FileHash -LiteralPath (Join-Path $Root $_) -Algorithm SHA256 })
    $hashes += @(Get-ChildItem -LiteralPath "$Root/src" -Recurse -File | Get-FileHash -Algorithm SHA256)
    $hashes += @(Get-ChildItem -LiteralPath "$Root/tests/test_support" -File | Get-FileHash -Algorithm SHA256)
    $hashes | Select-Object Path, Hash | ConvertTo-Json | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8
    $head = Invoke-CallbackCommand 'head' 'git' @('rev-parse', 'HEAD') $Root $LogDirectory
    Assert-CallbackOutcome $head -Stdout $head.StdoutText
    $build = Invoke-CallbackCommand 'cargo-build' 'cargo' @('build', '--quiet', '--bin', 'cytlusc', '--message-format=json-render-diagnostics') $Root $LogDirectory
    Assert-CallbackOutcome $build -Stdout $build.StdoutText -Stderr $build.StderrText
    $cytlus = Get-CytlusCargoExecutable $build.StdoutText
    Get-FileHash -LiteralPath $cytlus -Algorithm SHA256 | Select-Object Path, Hash |
        ConvertTo-Json | Set-Content "$LogDirectory/compiler-hash.json" -Encoding utf8
    foreach ($Family in $compilers) {
        $CCompiler = if ($Family -ceq 'msvc') { Initialize-MsvcEnvironment } else {
            (Get-Command $Family -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
        }
        if (-not $CCompiler) { throw 'MSVC x64 build tools were not found' }
        $probe = Join-Path $Root 'tests/test_support/compiler_family.c.in'
        $probeArgs = if ($Family -ceq 'msvc') { @('/nologo', '/EP', '/Tc', $probe) } else { @('-E', '-P', '-x', 'c', $probe) }
        $familyResult = Invoke-CallbackCommand "family-$Family" $CCompiler $probeArgs $Root $LogDirectory
        $probeStderr = if ($Family -ceq 'msvc') { [IO.Path]::GetFileName($probe) + "`r`n" } else { '' }
        Assert-CallbackOutcome $familyResult -Stdout $familyResult.StdoutText -Stderr $probeStderr
        if ($familyResult.StdoutText.Trim() -cne $Family) { throw "compiler family mismatch: $Family" }
        foreach ($Standard in $standards) {
            foreach ($Optimization in $optimizations) {
                foreach ($mode in $profiles) {
                    foreach ($case in $cases) {
                        $lane = "$Family-$Standard-$Optimization-$mode"
                        $directory = Join-Path $LogDirectory "$lane/$($case.Name)"
                        $null = [IO.Directory]::CreateDirectory($directory)
                        $observation = [ordered]@{ Configuration = $lane; Case = $case.Name; Passed = $false; Reason = '' }
                        try {
                            $source = Join-Path $Root $case.Source
                            $cliArguments = if ($mode -ceq 'freestanding') { @('--freestanding', $source) } else { @($source) }
                            $conversion = Invoke-CallbackCommand 'transpile' $cytlus $cliArguments $Root $directory
                            Assert-CallbackOutcome $conversion -Stdout $conversion.StdoutText
                            if ($case.PSObject.Properties['CallbackEntries']) {
                                Assert-CallbackEntries $conversion.StdoutText $case.CallbackEntries
                            }
                            $generated = Join-Path $directory 'scenario.c'
                            [IO.File]::WriteAllText($generated, $conversion.StdoutText, $Utf8)
                            $objects = @(Invoke-Compile 'generated' $generated $directory (Join-Path $Root $case.Header) -Freestanding:($mode -ceq 'freestanding'))
                            $index = 0
                            foreach ($supportSource in $case.SupportSources) {
                                $objects += Invoke-Compile "support-$index" (Join-Path $Root $supportSource) $directory
                                $index++
                            }
                            if ($mode -ceq 'freestanding') {
                                $objects += Invoke-Compile 'trap-handler' "$PSScriptRoot/trap_handler.c" $directory
                            }
                            $executable = Join-Path $directory 'program.exe'
                            $linkArgs = if ($Family -ceq 'msvc') { @('/nologo') + $objects + @("/Fe$executable") } else { $objects + @('-o', $executable) }
                            $link = Invoke-CallbackCommand 'link' $CCompiler $linkArgs $Root $directory
                            Assert-CallbackCompileOutcome $link ($Family -ceq 'msvc')
                            $program = Invoke-CallbackCommand 'program' $executable @() $Root $directory 5000
                            Assert-CallbackCase $program $case $mode
                            $observation.Passed = $true
                            Write-Output "PASS $lane $($case.Name)"
                        } catch {
                            $observation.Reason = $_.Exception.Message
                            $Failures.Add("$lane $($case.Name): $($observation.Reason)")
                            Write-Output "FAIL $lane $($case.Name): $($observation.Reason)"
                        } finally {
                            $Observations.Add([pscustomobject]$observation)
                        }
                    }
                }
            }
        }
    }
} catch {
    $Failures.Add($_.Exception.Message)
    Write-Output "ERROR $($_.Exception.Message)"
} finally {
    $passed = @($Observations | Where-Object Passed).Count
    [ordered]@{ Observations = @($Observations.ToArray()); Passed = $passed; Failures = @($Failures.ToArray()) } |
        ConvertTo-Json -Depth 6 | Set-Content "$LogDirectory/summary.json" -Encoding utf8
    Write-Output "合計: $($passed + $Failures.Count)  PASS: $passed  FAIL: $($Failures.Count)  SKIP: 0"
    Write-Output "logs: $LogDirectory"
}
if ($Failures.Count -gt 0) { exit 1 }
exit 0
